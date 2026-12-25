//! Mails admins about platforms whose scores do not arrive. Runs once a day and exits.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::failure_digest::{self, FailingLink, Pause};
use headless_lms_models::lti::lti_platform_resource_links::{self, LtiLineItemProblem};
use headless_lms_models::lti::scored_content::ScoredContent;
use headless_lms_models::roles::{self, RoleDomain, UserRole};
use headless_lms_models::{
    ModelResult, courses, email_deliveries,
    email_templates::{self, EmailTemplateType},
    exams,
};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::config::{database_pool::DatabasePoolConfig, program_config::ProgramConfig};
use crate::setup_tracing;

const LANGUAGE: &str = "en";

/// Sends the day's mail, if there is anything to tell. Does nothing with LTI disabled.
pub async fn main() -> anyhow::Result<()> {
    ProgramConfig::ensure_default_rust_log_for_workers();
    setup_tracing()?;
    let config = ApplicationConfiguration::try_from_env()?.lti_configuration;
    if !config.enabled {
        info!("LTI is not enabled, so there are no failures to report.");
        return Ok(());
    }
    let base_url = ProgramConfig::required("BASE_URL")?;
    let pool = DatabasePoolConfig::WORKER
        .connect(&ProgramConfig::database_url_with_default())
        .await?;
    let mut conn = pool.acquire().await?;
    let base_url = base_url.trim_end_matches('/');
    let queued = send_digests(&mut conn, base_url, Utc::now()).await?;
    info!(queued, "Queued LTI failure digests.");
    Ok(())
}

/// One mail per recipient, about all platforms. Trouble that lasts is told every day. Returns how many were
/// queued.
async fn send_digests(
    conn: &mut PgConnection,
    base_url: &str,
    now: DateTime<Utc>,
) -> anyhow::Result<usize> {
    let mut tx = conn.begin().await?;
    let links = failure_digest::get_failing_links(&mut tx, now).await?;
    let pauses = failure_digest::get_long_pauses(&mut tx, now).await?;
    if links.is_empty() && pauses.is_empty() {
        tx.rollback().await?;
        return Ok(0);
    }
    let Some(template_id) = get_template_id(&mut tx).await? else {
        warn!(
            "No email template of type lti_failure_digest in language {LANGUAGE} exists, so no digest is sent. Create one to start sending."
        );
        tx.rollback().await?;
        return Ok(0);
    };
    let recipients = recipients(&mut tx).await?;
    if recipients.is_empty() {
        warn!("Nobody would get the LTI failure digest, so none is sent.");
        tx.rollback().await?;
        return Ok(0);
    }
    let placeholders = placeholders(&mut tx, base_url, &links, &pauses).await?;
    for user_id in &recipients {
        email_deliveries::insert_email_delivery_with_placeholders(
            &mut tx,
            *user_id,
            template_id,
            &placeholders,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(recipients.len())
}

/// Who gets the digest.
async fn recipients(conn: &mut PgConnection) -> ModelResult<BTreeSet<Uuid>> {
    let roles = roles::get(conn, RoleDomain::Global).await?;
    Ok(roles
        .into_iter()
        .filter(|role| role.role == UserRole::Admin)
        .map(|role| role.user_id)
        .collect())
}

async fn get_template_id(conn: &mut PgConnection) -> ModelResult<Option<Uuid>> {
    let template = email_templates::get_generic_email_template_by_type_and_language(
        conn,
        EmailTemplateType::LtiFailureDigest,
        LANGUAGE,
    )
    .await;
    Ok(template.optional()?.map(|template| template.id))
}

/// Values for the `lti_failure_digest` template. Keys must match the seeded template and
/// [`EmailTemplateType::sample_placeholders`]. No value may name a learner or tell a score.
async fn placeholders(
    conn: &mut PgConnection,
    base_url: &str,
    links: &[FailingLink],
    pauses: &[Pause],
) -> anyhow::Result<serde_json::Value> {
    // What went wrong with each platform, by name.
    let mut platforms: BTreeMap<(&str, Uuid), Vec<String>> = BTreeMap::new();
    for pause in pauses {
        let subject = match pause.resource_link_id {
            Some(link_id) => format!("{}: has", place_name(conn, link_id).await?),
            None => "has".to_string(),
        };
        let part = format!(
            "{subject} not worked since {} UTC, so scores are sent less often until one is accepted",
            pause.failing_since.format("%B %-d, %Y at %H:%M")
        );
        let platform = (pause.platform_name.as_str(), pause.registration_id);
        platforms.entry(platform).or_default().push(part);
    }
    for link in links {
        let place = place_name(conn, link.resource_link_id).await?;
        let platform = (link.platform_name.as_str(), link.registration_id);
        let parts = platforms.entry(platform).or_default();
        if link.given_up > 0 || link.failing > 0 {
            parts.push(format!(
                "{place}: {} given up, {} still tried",
                link.given_up, link.failing
            ));
        }
        if let Some(problem) = link.problem {
            parts.push(format!(
                "{place}: no scores can be sent, because {}",
                describe(problem)
            ));
        }
    }
    // Mails have no line breaks in values.
    let details: Vec<String> = platforms
        .iter()
        .map(|((name, _), parts)| format!("[{name}] {}.", parts.join("; ")))
        .collect();
    Ok(json!({
        "PLATFORM_COUNT": platforms.len(),
        "GIVEN_UP_COUNT": links.iter().map(|link| link.given_up).sum::<i64>(),
        "FAILING_COUNT": links.iter().map(|link| link.failing).sum::<i64>(),
        "DETAILS": details.join(" "),
        "LOG_LINK": format!("{base_url}/manage/lti/launches?view=service-calls"),
    }))
}

fn describe(problem: LtiLineItemProblem) -> &'static str {
    match problem {
        LtiLineItemProblem::AnotherLink => {
            "the grade column that the platform named is another link's"
        }
        LtiLineItemProblem::NoOwner => "the platform does not say whose its grade column is",
        LtiLineItemProblem::NoScope => "the platform does not let this app read its grade columns",
        LtiLineItemProblem::AnotherSite => {
            "the grade column that the platform named is on another site"
        }
        LtiLineItemProblem::Gone => "the platform does not have the grade column any more",
    }
}

/// The exam or course a link opens.
async fn place_name(conn: &mut PgConnection, resource_link_id: Uuid) -> anyhow::Result<String> {
    let link = lti_platform_resource_links::get_by_id(conn, resource_link_id)
        .await
        .optional()?;
    let content = match link {
        Some(link) => ScoredContent::of_target(conn, link.target).await?,
        None => None,
    };
    let name = match content {
        Some(ScoredContent::Exam(exam_id)) => exams::get(conn, exam_id)
            .await
            .optional()?
            .map(|exam| format!("Exam {}", exam.name)),
        Some(ScoredContent::Course { language_group }) => {
            let courses =
                courses::get_by_course_language_group_ids(conn, &[language_group]).await?;
            courses
                .first()
                .map(|course| format!("Course {}", course.name))
        }
        None => None,
    };
    Ok(name.unwrap_or_else(|| "Deleted content".to_string()))
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use headless_lms_models::lti::lti_scores::{self, LtiScoreStatus, ScoreFailure};
    use headless_lms_models::lti::{
        lti_delivery_pauses, lti_score_changes, platform_history, target::LtiTarget,
    };
    use headless_lms_models::pages::{self, NewPage};
    use headless_lms_models::test_helper::*;

    use super::*;
    use crate::programs::seed::seed_generic_emails::seed_lti_failure_digest_template;

    async fn mails(conn: &mut PgConnection, user: Uuid) -> Vec<serde_json::Value> {
        email_deliveries::get_placeholders_for_user_for_testing(conn, user)
            .await
            .unwrap()
            .into_iter()
            .flatten()
            .collect()
    }

    #[tokio::test]
    async fn admins_are_told_every_day_and_nobody_is_named() {
        insert_data!(:tx, :user, :org);
        insert_data!(tx: tx; user: admin);
        roles::insert(tx.as_mut(), admin, UserRole::Admin, RoleDomain::Global)
            .await
            .unwrap();
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        // An exam without a page counts as deleted.
        pages::insert_exam_page(
            tx.as_mut(),
            exam,
            NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: "/".to_string(),
                title: "Exam".to_string(),
                course_id: None,
                exam_id: Some(exam),
                chapter_id: None,
                front_page_of_chapter_id: None,
                content_search_language: None,
                hidden: false,
            },
            admin,
        )
        .await
        .unwrap();
        let exam_name = exams::get(tx.as_mut(), exam).await.unwrap().name;
        let target = LtiTarget::Exam(exam);
        insert_data!(tx: tx; user: waiting);
        let learners = [user, waiting];
        let link =
            insert_opened_lti_platform_link(tx.as_mut(), registration, target, &learners).await;
        let changed = lti_score_changes::ScoreChangeKind::Changed;
        lti_score_changes::link_changed(tx.as_mut(), link, None, changed)
            .await
            .unwrap();
        let score = merged_lti_score(tx.as_mut(), registration).await;
        let failure = ScoreFailure {
            message: "Failed",
            http_status: None,
            failing_since: Some(Utc::now()),
            retry_at: None,
        };
        lti_scores::failed(tx.as_mut(), score, failure)
            .await
            .unwrap();
        let score = merged_lti_score(tx.as_mut(), registration).await;
        let (held, until) = (LtiScoreStatus::Waiting, Utc::now() + Duration::days(1));
        lti_scores::rest(tx.as_mut(), score, held, until)
            .await
            .unwrap();
        lti_platform_resource_links::edit_for_testing(tx.as_mut(), link, |it| {
            it.line_item_url = None;
            it.named_line_item_url = Some("x".to_string());
            it.line_item_problem = Some(LtiLineItemProblem::NoScope);
        })
        .await
        .unwrap();

        // The mail is about every platform, sorted by name.
        let paused = insert_lti_platform_registration(tx.as_mut()).await.id;
        for (id, name) in [
            (paused, "Another platform"),
            (registration, "Some platform"),
        ] {
            edit_lti_platform_registration(tx.as_mut(), id, |it| it.name = name.to_string()).await;
        }
        let waits = insert_opened_lti_platform_link(tx.as_mut(), paused, target, &[waiting]).await;
        lti_score_changes::link_changed(tx.as_mut(), waits, None, changed)
            .await
            .unwrap();
        merged_lti_score(tx.as_mut(), paused).await;
        let name = "Some platform";
        lti_delivery_pauses::add_failure(tx.as_mut(), paused, None)
            .await
            .unwrap();
        platform_history::move_back_for_testing(tx.as_mut(), paused, Duration::hours(2))
            .await
            .unwrap();
        lti_delivery_pauses::pause(tx.as_mut(), paused, None, Utc::now())
            .await
            .unwrap();
        let pauses = failure_digest::get_long_pauses(tx.as_mut(), Utc::now()).await;
        let since = pauses.unwrap()[0].failing_since;
        let since = since.format("%B %-d, %Y at %H:%M");

        let base_url = "https://example.com";
        let now = Utc::now();
        // Without a template nothing is lost either.
        let templates = email_templates::get_all_email_templates(tx.as_mut())
            .await
            .unwrap();
        for template in templates {
            if template.email_template_type == EmailTemplateType::LtiFailureDigest {
                email_templates::delete_email_template(tx.as_mut(), template.id)
                    .await
                    .unwrap();
            }
        }
        let queued = send_digests(tx.as_mut(), base_url, now).await;
        assert_eq!(queued.unwrap(), 0);
        seed_lti_failure_digest_template(tx.as_mut()).await.unwrap();
        for _ in 0..2 {
            let queued = send_digests(tx.as_mut(), base_url, now).await;
            assert!(queued.unwrap() > 0);
        }

        assert_eq!(
            mails(tx.as_mut(), user).await,
            Vec::<serde_json::Value>::new()
        );
        let mails = mails(tx.as_mut(), admin).await;
        assert_eq!(mails.len(), 2);
        let mail = &mails[0];
        assert_eq!(mail["GIVEN_UP_COUNT"], 1);
        assert_eq!(mail["FAILING_COUNT"], 0);
        assert_eq!(
            mail["DETAILS"],
            format!(
                "[Another platform] has not worked since {since} UTC, so scores are sent less often until one is accepted. [{name}] Exam {exam_name}: 1 given up, 0 still tried; Exam {exam_name}: no scores can be sent, because the platform does not let this app read its grade columns."
            )
        );
        assert_eq!(mail["PLATFORM_COUNT"], 2);
        assert!(mail["LOG_LINK"].as_str().unwrap().starts_with(base_url));
        assert!(!mail.to_string().contains(&user.to_string()));

        let sample = EmailTemplateType::LtiFailureDigest.sample_placeholders(base_url);
        let keys: BTreeSet<&String> = mail.as_object().unwrap().keys().collect();
        assert_eq!(keys, sample.keys().collect());
    }
}
