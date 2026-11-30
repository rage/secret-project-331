use std::{error::Error as StdError, time::Duration};

use crate::config::program_config::ProgramConfig;
use crate::prelude::*;
use crate::programs::teacher_newsletter::newsletter_item::TeacherNewsletterItem;
use crate::setup_tracing;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use futures::{FutureExt, StreamExt};
use headless_lms_models::email_deliveries::{
    Email, EmailDeliveryErrorInsert, FETCH_LIMIT, RETRY_WINDOW_SECS, fetch_emails,
    increment_retry_and_mark_non_retryable, increment_retry_and_schedule,
    insert_email_delivery_error, mark_as_sent, maybe_purge_expired_recipient_addresses,
};
use headless_lms_models::email_layouts::{self, EmailLayout, ResolvedLayout};
use headless_lms_models::email_templates::EmailTemplateType;
use headless_lms_models::teacher_newsletter::get_newsletter_items;
use headless_lms_models::user_email_codes::UserEmailCodePurpose;
use headless_lms_models::user_passwords::get_unused_reset_password_token_with_user_id;
use headless_lms_utils::backoff;
use headless_lms_utils::email_processor::{
    self, EmailGutenbergBlock, EmailRenderInput, RenderedEmail, TeacherNewsletterContent,
};
use lettre::transport::smtp::Error as SmtpError;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{
    Message, SmtpTransport, Transport,
    message::{MultiPart, SinglePart, header},
};
use once_cell::sync::Lazy;
use secrecy::ExposeSecret;
use sqlx::{Connection, PgConnection, PgPool};
use std::collections::HashMap;
use uuid::Uuid;
const BATCH_SIZE: usize = FETCH_LIMIT as usize;

/// How often the sender asks the model to purge expired recipient addresses. The model then rolls its
/// own 1 in 10 chance, so a sweep lands roughly every ten hours.
const RECIPIENT_ADDRESS_PURGE_INTERVAL: Duration = Duration::from_secs(60 * 60);

const BASE_BACKOFF_SECS: i64 = 60;
const MAX_BACKOFF_SECS: i64 = 24 * 60 * 60;
const JITTER_SECS: i64 = 30;

static SMTP_FROM: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("SMTP_FROM").expect("No moocfi email found in the env variables.")
});
/// The same variable the server reads into `ApplicationConfiguration::base_url`: a mailed link has to
/// point at the environment that minted its token. Not `FRONTEND_BASE_URL`, which no overlay sets, so
/// reading that sends dev and test links to production.
static BASE_URL: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("BASE_URL").expect("No BASE_URL found in the env variables.")
});
static SMTP_HOST: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("SMTP_HOST").expect("No email relay found in the env variables.")
});
static DB_URL: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("DATABASE_URL").expect("No db url found in the env variables.")
});
static SMTP_MESSAGE_ID_DOMAIN: Lazy<String> = Lazy::new(|| {
    ProgramConfig::optional("SMTP_MESSAGE_ID_DOMAIN")
        .and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
        .or_else(|| infer_email_domain(SMTP_FROM.as_str()))
        .unwrap_or_else(|| "courses.mooc.fi".to_string())
});
static SMTP_USER: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("SMTP_USER").expect("No smtp user found in env variables.")
});
static SMTP_PASS: Lazy<String> = Lazy::new(|| {
    ProgramConfig::required("SMTP_PASS").expect("No smtp password found in env variables.")
});
/// When set, mail goes to `SMTP_HOST` on this port without TLS, for the local Mailpit in dev and
/// test. Unset, the sender uses implicit TLS on port 465.
static SMTP_PLAINTEXT_PORT: Lazy<Option<u16>> = Lazy::new(|| {
    ProgramConfig::optional("SMTP_PLAINTEXT_PORT").map(|port| {
        port.trim()
            .parse()
            .expect("SMTP_PLAINTEXT_PORT is not a port number.")
    })
});

/// Sends one batch of due emails. `warned_layouts` is the `updated_at` of each layout last checked
/// for problems, so each version is warned about once rather than every batch.
pub async fn mail_sender(
    pool: &PgPool,
    mailer: &SmtpTransport,
    warned_layouts: &mut HashMap<Uuid, DateTime<Utc>>,
) -> Result<()> {
    let mut conn = pool.acquire().await?;

    // Read per batch so a replaced layout takes effect without restarting the sender, and before
    // claiming: a failure after claiming would hold the rows until their lease runs out.
    let layouts = email_layouts::get_all_live(&mut conn).await?;
    warn_about_layout_problems(&layouts, warned_layouts);

    let emails = fetch_emails(&mut conn).await?;

    let mut futures = tokio_stream::iter(emails)
        .map(|email| {
            let email_id = email.id;
            let layout = ResolvedLayout::for_language(&layouts, email.language.as_deref());
            send_message(email, mailer, pool.clone(), layout).inspect(move |r| {
                if let Err(err) = r {
                    tracing::error!("Failed to send email {}: {}", email_id, err)
                }
            })
        })
        .buffer_unordered(BATCH_SIZE);

    while futures.next().await.is_some() {}

    Ok(())
}

fn warn_about_layout_problems(
    layouts: &[EmailLayout],
    warned_layouts: &mut HashMap<Uuid, DateTime<Utc>>,
) {
    for layout in layouts {
        if warned_layouts.get(&layout.id) == Some(&layout.updated_at) {
            continue;
        }
        for warning in email_processor::layout_warnings(&layout.html) {
            tracing::warn!(
                "Email layout {} (language {:?}): {}",
                layout.id,
                layout.language,
                warning
            );
        }
    }
    *warned_layouts = layouts
        .iter()
        .map(|layout| (layout.id, layout.updated_at))
        .collect();
}

pub async fn send_message(
    email: Email,
    mailer: &SmtpTransport,
    pool: PgPool,
    layout: ResolvedLayout<'_>,
) -> Result<()> {
    let mut conn = pool.acquire().await?;
    tracing::info!("Email send messages...");

    let now = Utc::now();
    let attempt = email.retry_count + 1;
    if retry_window_expired(email.first_failed_at, now) {
        tracing::warn!(
            "Retry window expired for email {} (first_failed_at={:?})",
            email.id,
            email.first_failed_at
        );
        record_non_retryable_failure(
            &mut conn,
            email.id,
            attempt,
            "retry_window_expired",
            format!(
                "Retry window expired before send attempt (email_id={}, user_id={:?}, template={:?}, first_failed_at={:?})",
                email.id, email.user_id, email.template_type, email.first_failed_at
            ),
        )
        .await?;
        return Ok(());
    }

    let parsed = email
        .subject
        .as_deref()
        .context("No subject")
        .and_then(|subject| {
            let body = email.body.as_ref().context("No body")?;
            let blocks: Vec<EmailGutenbergBlock> =
                serde_json::from_value(body.clone()).context("Failed to parse email body JSON")?;
            Ok((subject, blocks))
        });
    let (subject, blocks) = match parsed {
        Ok(parsed) => parsed,
        Err(err) => {
            record_message_build_failure(&mut conn, &email, attempt, &err).await?;
            return Ok(());
        }
    };

    let replacements = if email.is_test {
        placeholder_bag_replacements(email.placeholders.as_ref())
    } else if let Some(template_type) = email.template_type {
        let template_result = template_replacements(
            &mut conn,
            template_type,
            email.id,
            email.user_id,
            email.placeholders.as_ref(),
            attempt,
        )
        .await?;
        match template_result {
            TemplateReplacements::Ready(replacements) => replacements,
            TemplateReplacements::Abandoned => return Ok(()),
        }
    } else {
        HashMap::new()
    };

    let rendered = match email.template_type {
        Some(EmailTemplateType::TeacherNewsletter) => {
            let teacher_newsletter_email_content =
                build_teacher_newsletter(&mut conn, email.user_id, email.id).await?;
            email_processor::render_newsletter(
                EmailRenderInput {
                    layout_html: layout.html,
                    theme: layout.theme,
                    subject,
                    body: blocks,
                    language: email.language.as_deref().unwrap_or_default(),
                    replacements: &replacements,
                },
                teacher_newsletter_email_content,
            )
        }
        _ => email_processor::render_email(EmailRenderInput {
            layout_html: layout.html,
            theme: layout.theme,
            subject,
            body: blocks,
            language: email.language.as_deref().unwrap_or_default(),
            replacements: &replacements,
        }),
    };

    if !rendered.unfilled_placeholders.is_empty() {
        tracing::warn!(
            "Email {} has placeholders with no value, sent as typed: {:?}",
            email.id,
            rendered.unfilled_placeholders
        );
    }

    let msg = match build_email_message(&email, attempt, rendered) {
        Ok(msg) => msg,
        Err(err) => {
            record_message_build_failure(&mut conn, &email, attempt, &err).await?;
            return Ok(());
        }
    };

    match mailer.send(&msg) {
        Ok(_) => {
            tracing::info!("Email sent successfully {}", email.id);
            mark_as_sent(&mut conn, email.id)
                .await
                .context("Couldn't mark as sent")?;
        }
        Err(err) => {
            let is_transient = is_transient_smtp_error(&err);
            let (error_code, smtp_response, smtp_response_code) = extract_smtp_error_details(&err);

            tracing::error!(
                "SMTP send failed for {} (attempt {}, transient={}): {:?}",
                email.id,
                attempt,
                is_transient,
                err
            );

            let mut tx = (*conn)
                .begin()
                .await
                .context("Couldn't start email failure transaction")?;

            insert_email_delivery_error(
                &mut tx,
                EmailDeliveryErrorInsert {
                    email_delivery_id: email.id,
                    attempt,
                    error_message: err.to_string(),
                    error_code,
                    smtp_response,
                    smtp_response_code,
                    is_transient,
                },
            )
            .await
            .context("Couldn't insert email delivery error history")?;

            if is_transient {
                if retry_window_expired(Some(email.first_failed_at.unwrap_or(now)), now) {
                    increment_retry_and_mark_non_retryable(&mut tx, email.id)
                        .await
                        .context("Couldn't close expired retryable email")?;
                } else {
                    // `retry_count` is pre-increment from the claimed row; using it here keeps
                    // backoff aligned with the next failed-attempt number.
                    let next_retry_at = compute_next_retry_at(now, email.retry_count);
                    increment_retry_and_schedule(&mut tx, email.id, Some(next_retry_at))
                        .await
                        .context("Couldn't schedule retry")?;
                }
            } else {
                increment_retry_and_mark_non_retryable(&mut tx, email.id)
                    .await
                    .context("Couldn't close non-retryable email")?;
            }

            tx.commit()
                .await
                .context("Couldn't commit email failure transaction")?;
        }
    };

    Ok(())
}

enum TemplateReplacements {
    Ready(HashMap<String, String>),
    Abandoned,
}

async fn template_replacements(
    conn: &mut PgConnection,
    template_type: EmailTemplateType,
    email_id: Uuid,
    user_id: Option<Uuid>,
    placeholders: Option<&serde_json::Value>,
    attempt: i32,
) -> anyhow::Result<TemplateReplacements> {
    let mut replacements = HashMap::new();

    if template_type == EmailTemplateType::Generic {
        return Ok(TemplateReplacements::Ready(replacements));
    }

    if template_type == EmailTemplateType::TeacherNewsletter {
        return Ok(TemplateReplacements::Ready(replacements));
    }

    if template_type.uses_placeholder_bag() {
        return Ok(TemplateReplacements::Ready(placeholder_bag_replacements(
            placeholders,
        )));
    }

    // Every remaining template derives its values from an account.
    let Some(user_id) = user_id else {
        let msg = format!(
            "Template {template_type:?} requires a user but the delivery is addressed to a raw address"
        );
        record_non_retryable_failure(conn, email_id, attempt, "template", msg).await?;
        return Ok(TemplateReplacements::Abandoned);
    };

    let purpose = match template_type {
        EmailTemplateType::ResetPasswordEmail => {
            if let Some(token_str) =
                get_unused_reset_password_token_with_user_id(conn, user_id).await?
            {
                let reset_url = format!(
                    "{}/reset-user-password/{}",
                    BASE_URL.trim_end_matches('/'),
                    token_str.token
                );

                replacements.insert("RESET_LINK".to_string(), reset_url);
            } else {
                let msg = anyhow::anyhow!("No reset token found for user {}", user_id);
                record_non_retryable_failure(conn, email_id, attempt, "template", msg.to_string())
                    .await?;
                return Ok(TemplateReplacements::Abandoned);
            }
            None
        }
        EmailTemplateType::DeleteUserEmail => Some(UserEmailCodePurpose::AccountDeletion),
        EmailTemplateType::ConfirmEmailCode => Some(UserEmailCodePurpose::StaffLogin),
        EmailTemplateType::VerifyEmailAddress => {
            Some(UserEmailCodePurpose::EmailOwnershipVerification)
        }
        EmailTemplateType::VerifyNetwork => Some(UserEmailCodePurpose::NetworkVerification),
        // Handled above. Listed rather than caught by `_` so a new template type is a compile error.
        EmailTemplateType::Generic
        | EmailTemplateType::TeacherNewsletter
        | EmailTemplateType::CreditRegistrationAccountLinking
        | EmailTemplateType::CreditRegistrationActionNeeded
        | EmailTemplateType::CreditRegistrationRegistered
        | EmailTemplateType::CourseDesignerWeeklyDigest => None,
    };

    if let Some(purpose) = purpose {
        let Some(code) =
            headless_lms_models::user_email_codes::get_unused_user_email_code_with_user_id(
                conn, user_id, purpose,
            )
            .await?
        else {
            let msg = format!("No {purpose:?} code found for user {user_id}");
            record_non_retryable_failure(conn, email_id, attempt, "template", msg).await?;
            return Ok(TemplateReplacements::Abandoned);
        };
        replacements.insert("CODE".to_string(), code.code.expose_secret().to_string());
    }

    Ok(TemplateReplacements::Ready(replacements))
}

/// Turns a delivery's placeholder bag into `{{KEY}}` substitutions. Nested objects and arrays are
/// skipped: there is no sensible rendering for them in body text.
fn placeholder_bag_replacements(
    placeholders: Option<&serde_json::Value>,
) -> HashMap<String, String> {
    let Some(serde_json::Value::Object(bag)) = placeholders else {
        return HashMap::new();
    };
    bag.iter()
        .filter_map(|(key, value)| {
            let rendered = match value {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            Some((key.clone(), rendered))
        })
        .collect()
}

async fn build_teacher_newsletter(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    email_delivery_id: Uuid,
) -> Result<TeacherNewsletterContent> {
    let courses =
        headless_lms_models::courses::all_courses_with_role_teacher_for_user(conn, user_id).await?;

    if courses.is_empty() {
        return Ok(TeacherNewsletterContent {
            html: String::new(),
            text: String::new(),
        });
    }

    let course_ids: Vec<Uuid> = courses.iter().map(|course| course.id).collect();

    let period =
        headless_lms_models::teacher_newsletter::get_teacher_newsletter_period_by_email_delivery_id(
            conn,
            email_delivery_id,
        )
        .await?;

    let period_start = period.period_start;
    let period_end = period.period_end;

    let newsletter_items =
        get_newsletter_items(conn, &course_ids, period_start, period_end).await?;

    let (html, text): (String, String) = newsletter_items
        .iter()
        .map(|i| {
            let course_name = courses
                .iter()
                .find(|c| c.id == i.course_id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "unknown course".to_string());

            let item = TeacherNewsletterItem {
                base_url: BASE_URL.clone(),
                course_id: i.course_id,
                course_name,
                returned_exercises_count: i.returned_exercises_count,
                completed_course_count: i.completed_course_count,
                started_course_count: i.started_course_count,
                flagged_cheaters_count_period: i.flagged_cheaters_count_period,
                flagged_cheaters_count_total: i.flagged_cheaters_count_total,
                unread_feedback_count_period: i64::from(i.unread_feedback_count_period),
                unread_feedback_count_total: i64::from(i.unread_feedback_count_total),
                proposal_count_period: i64::from(i.proposal_count_period),
                proposal_count_total: i64::from(i.proposal_count_total),
            };
            (item.as_html(), item.as_text())
        })
        .unzip();

    let unread_feedback_count: i64 = newsletter_items
        .iter()
        .map(|i| i.unread_feedback_count_total)
        .sum();
    let pending_proposals_count: i64 = newsletter_items
        .iter()
        .map(|i| i.proposal_count_total)
        .sum();
    let flagged_cheaters_count: i64 = newsletter_items
        .iter()
        .map(|i| i.flagged_cheaters_count_total)
        .sum();

    let summary_html = if unread_feedback_count == 0
        && pending_proposals_count == 0
        && flagged_cheaters_count == 0
    {
        String::new()
    } else {
        format!(
            r#"
            <table style="width: 100%;">
                <tbody>
                    <tr>
                        <td style="border: none; background: #FAF6E3; border-left: 2px solid #E0C341;">
                            <h2 style="margin-top: 0;">Items waiting for review: </h2>
                            <ul>
                            {}{}{}
                            </ul>
                            <p style="font-weight: bold; margin-bottom: 0;">See individual courses below for details</p>
                        </td>
                    </tr>
                </tbody>
            </table>
        "#,
            if unread_feedback_count > 0 {
                format!("<li>{unread_feedback_count} unread feedback</li>")
            } else {
                String::new()
            },
            if pending_proposals_count > 0 {
                format!("<li>{pending_proposals_count} pending proposals</li>")
            } else {
                String::new()
            },
            if flagged_cheaters_count > 0 {
                format!("<li>{flagged_cheaters_count} flagged cheaters</li>")
            } else {
                String::new()
            },
        )
    };

    let summary_text = if unread_feedback_count == 0
        && pending_proposals_count == 0
        && flagged_cheaters_count == 0
    {
        String::new()
    } else {
        format!(
            "Items waiting for review:\n{}{}{}\nSee individual courses below for details\n\n",
            if unread_feedback_count > 0 {
                format!("* {unread_feedback_count} unread feedback\n")
            } else {
                String::new()
            },
            if pending_proposals_count > 0 {
                format!("* {pending_proposals_count} pending proposals\n")
            } else {
                String::new()
            },
            if flagged_cheaters_count > 0 {
                format!("* {flagged_cheaters_count} flagged cheaters\n")
            } else {
                String::new()
            },
        )
    };

    let period_start_formatted = period_start.format("%Y-%m-%d");
    let period_end_formatted = period_end.format("%Y-%m-%d");

    Ok(TeacherNewsletterContent {
        html: format!(
            r#"<h2 style="text-align: center; font-size: 32px; font-style: italic;">Weekly update</h2>
            <p style="text-align: center; margin-bottom: 32px; font-style: italic;">({period_start_formatted} to {period_end_formatted})<p>
            {summary_html}
            {html}
            "#
        ),
        text: format!(
            "Weekly update ({period_start_formatted} to {period_end_formatted})\n{summary_text}\n{text}"
        ),
    })
}

fn build_email_message(email: &Email, attempt: i32, rendered: RenderedEmail) -> Result<Message> {
    Message::builder()
        .from(SMTP_FROM.parse()?)
        .to(email
            .to
            .parse()
            .with_context(|| format!("Invalid recipient address for email_id {}", email.id))?)
        .subject(rendered.subject)
        .message_id(Some(format!(
            "<{}-{}@{}>",
            email.id,
            attempt,
            SMTP_MESSAGE_ID_DOMAIN.as_str()
        )))
        .multipart(
            MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(header::ContentType::TEXT_PLAIN)
                        .body(rendered.plain_text),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(header::ContentType::TEXT_HTML)
                        .body(rendered.html),
                ),
        )
        .context("Failed to build email message")
}

fn infer_email_domain(value: &str) -> Option<String> {
    let candidate = value
        .rsplit('<')
        .next()
        .unwrap_or(value)
        .trim()
        .trim_end_matches('>')
        .trim();
    let (_, domain) = candidate.rsplit_once('@')?;
    let domain = domain.trim();
    if domain.is_empty() || domain.contains(' ') {
        None
    } else {
        Some(domain.to_string())
    }
}

async fn record_message_build_failure(
    conn: &mut PgConnection,
    email: &Email,
    attempt: i32,
    err: &anyhow::Error,
) -> Result<()> {
    tracing::error!(
        "Message construction failed for email {} (attempt {}): {:#}",
        email.id,
        attempt,
        err
    );
    record_non_retryable_failure(
        conn,
        email.id,
        attempt,
        "message_build",
        format!("Message construction failed: {err:#}"),
    )
    .await
}

pub async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    ProgramConfig::ensure_default_rust_log_for_workers();
    setup_tracing()?;
    tracing::info!("Email sender starting up...");

    if ProgramConfig::optional("SMTP_USER").is_none()
        || ProgramConfig::optional("SMTP_PASS").is_none()
    {
        tracing::warn!("SMTP user or password is missing or incorrect");
    }

    let pool = PgPool::connect(&DB_URL.to_string()).await?;
    let creds = Credentials::new(SMTP_USER.to_string(), SMTP_PASS.to_string());

    let builder = match *SMTP_PLAINTEXT_PORT {
        Some(port) => {
            tracing::warn!("Sending email without TLS to {}:{}", *SMTP_HOST, port);
            SmtpTransport::builder_dangerous(SMTP_HOST.as_str()).port(port)
        }
        None => SmtpTransport::relay(&SMTP_HOST).inspect_err(|e| {
            tracing::error!("Could not configure SMTP transport: {}", e);
        })?,
    };
    let mailer = builder.credentials(creds).build();

    let mut interval = tokio::time::interval(Duration::from_secs(10));
    // Startup counts as an attempt: pods restart often, and firing on the first tick would turn every
    // restart into another sweep.
    let mut last_purge_attempt = tokio::time::Instant::now();
    let mut warned_layouts = HashMap::new();
    loop {
        interval.tick().await;
        mail_sender(&pool, &mailer, &mut warned_layouts).await?;

        // An elapsed check rather than a second interval: another `tick().await` in this loop would
        // stall the 10 second send cycle until the hour was up and stop mail going out.
        if last_purge_attempt.elapsed() >= RECIPIENT_ADDRESS_PURGE_INTERVAL {
            last_purge_attempt = tokio::time::Instant::now();
            let purged = async {
                let mut conn = pool.acquire().await?;
                maybe_purge_expired_recipient_addresses(&mut conn).await
            }
            .await;
            // Logged, not propagated: an error out of main() restarts the pod, which would stop mail
            // going out over a retention sweep.
            match purged {
                Ok(purged) if purged > 0 => {
                    tracing::info!(
                        "Purged retained recipient addresses from {purged} email deliveries"
                    )
                }
                Ok(_) => {}
                Err(err) => tracing::error!("Failed to purge retained recipient addresses: {err}"),
            }
        }
    }
}

fn retry_window_expired(first_failed_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    backoff::window_expired(first_failed_at, now, RETRY_WINDOW_SECS)
}

fn compute_next_retry_at(now: DateTime<Utc>, retry_count: i32) -> DateTime<Utc> {
    let delay = backoff::exponential_backoff_secs(BASE_BACKOFF_SECS, MAX_BACKOFF_SECS, retry_count);
    backoff::next_attempt_at(now, delay, JITTER_SECS)
}

fn is_transient_smtp_error(err: &SmtpError) -> bool {
    if err.is_transient() {
        return true;
    }
    if err.is_timeout() || err.is_transport_shutdown() {
        return true;
    }
    has_io_error(err)
}

fn has_io_error(err: &SmtpError) -> bool {
    let mut source = err.source();
    while let Some(inner) = source {
        if inner.is::<std::io::Error>() {
            return true;
        }
        source = inner.source();
    }
    false
}

fn extract_smtp_error_details(err: &SmtpError) -> (Option<String>, Option<String>, Option<i32>) {
    let smtp_response_code = err.status().map(|code| i32::from(u16::from(code)));

    let error_code = if err.is_transient() {
        Some("transient".to_string())
    } else if err.is_permanent() {
        Some("permanent".to_string())
    } else if err.is_timeout() {
        Some("timeout".to_string())
    } else if has_io_error(err) {
        Some("network_io".to_string())
    } else if err.is_transport_shutdown() {
        Some("transport_shutdown".to_string())
    } else if err.is_response() {
        Some("response".to_string())
    } else if err.is_client() {
        Some("client".to_string())
    } else {
        None
    };

    let smtp_response = err.source().map(|source| source.to_string());

    (error_code, smtp_response, smtp_response_code)
}

async fn record_non_retryable_failure(
    conn: &mut PgConnection,
    email_id: Uuid,
    attempt: i32,
    error_code: &'static str,
    message: String,
) -> Result<()> {
    let mut tx = (*conn)
        .begin()
        .await
        .context("Couldn't start template failure transaction")?;

    insert_email_delivery_error(
        &mut tx,
        EmailDeliveryErrorInsert {
            email_delivery_id: email_id,
            attempt,
            error_message: message,
            error_code: Some(error_code.to_string()),
            smtp_response: None,
            smtp_response_code: None,
            is_transient: false,
        },
    )
    .await
    .context("Couldn't insert email delivery error history")?;

    increment_retry_and_mark_non_retryable(&mut tx, email_id)
        .await
        .context("Couldn't mark email as non-retryable for template error")?;

    tx.commit()
        .await
        .context("Couldn't commit template failure transaction")?;

    Ok(())
}
