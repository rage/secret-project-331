/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/score-deliveries`.

Scores sent to platforms.
*/

use std::collections::{HashMap, HashSet};

use headless_lms_lti::score_sources::exam::{ExamHoldReason, hold_reasons};
use headless_lms_models::lti::course_link_scores::{self, CourseLinkScores};
use headless_lms_models::lti::exam_scores::{self, ExamLink};
use headless_lms_models::lti::lti_platform_deployments;
use headless_lms_models::lti::lti_platform_resource_links::{self, LtiPlatformResourceLink};
use headless_lms_models::lti::lti_scores::{self, LtiScoreOverview, LtiScoreStatus};
use headless_lms_models::lti::scored_content::ScoredContent;
use headless_lms_utils::strings::non_empty_trimmed;
use utoipa::{OpenApi, ToSchema};

use super::exam_publications::record_change;
use crate::domain::authorization::AuthorizationToken;
use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(
    get_exam_lti_scores,
    get_course_link_scores,
    resend_scores,
    set_scores_stopped
))]
pub(crate) struct MainFrontendLtiScoreDeliveriesApiDoc;

/// Whose scores to send again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
pub struct ResendLtiScoresPayload {
    /// Everyone who has opened the link when absent.
    pub user_id: Option<Uuid>,
}

/// Whether to stop the scores of a link or send them again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
pub struct SetLtiScoresStoppedPayload {
    pub is_stopped: bool,
}

/// One learner's score through one of the exam's links.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ExamLtiScore {
    #[serde(flatten)]
    pub score: LtiScoreOverview,
    /// Why a waiting score may not be sent yet.
    pub hold_reason: Option<ExamHoldReason>,
}

/// The exam's links and the scores through them. A score names its link by `resource_link_id`.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ExamLtiScores {
    pub links: Vec<ExamLink>,
    pub scores: Vec<ExamLtiScore>,
}

/// The change and then the platform's course, for the launch log.
fn detail_of(is_stopped: bool, link: &LtiPlatformResourceLink) -> String {
    let change = if is_stopped { "stopped" } else { "sent again" };
    let title = link.context_title.as_deref().and_then(non_empty_trimmed);
    let course = title.or(link.context_id.as_deref()).unwrap_or_default();
    format!("scores to a course on the platform {change}: {course}")
}

async fn get_exam_scores(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> Result<ExamLtiScores, ControllerError> {
    let links = exam_scores::get_links(conn, exam_id).await?;
    let sending: HashSet<Uuid> = links
        .iter()
        .filter(|link| link.is_sending && link.scores_stopped_at.is_none())
        .map(|link| link.resource_link_id)
        .collect();
    let scores = lti_scores::get_by_exam(conn, exam_id).await?;
    let is_waiting = |score: &LtiScoreOverview| {
        score.status == LtiScoreStatus::Waiting && sending.contains(&score.resource_link_id)
    };
    let waiting: HashSet<Uuid> = scores
        .iter()
        .filter(|score| is_waiting(score))
        .map(|score| score.user_id)
        .collect();
    let reasons = if waiting.is_empty() {
        HashMap::new()
    } else {
        hold_reasons(conn, exam_id, &waiting).await?
    };
    let scores = scores
        .into_iter()
        .map(|score| ExamLtiScore {
            hold_reason: reasons
                .get(&score.user_id)
                .copied()
                .filter(|_| is_waiting(&score)),
            score,
        })
        .collect();
    Ok(ExamLtiScores { links, scores })
}

/// Requires `action` on what a link opens. A course's links cover its language versions, so all of them
/// count. A link whose content is gone is left to global admins.
async fn authorize_content(
    conn: &mut PgConnection,
    action: Act,
    user_id: Uuid,
    content: Option<ScoredContent>,
) -> Result<AuthorizationToken, ControllerError> {
    let language_group = match content {
        Some(ScoredContent::Exam(exam_id)) => {
            return Ok(authorize(conn, action, Some(user_id), Res::Exam(exam_id)).await?);
        }
        Some(ScoredContent::Course { language_group }) => vec![language_group],
        None => Vec::new(),
    };
    let courses = models::courses::get_by_course_language_group_ids(conn, &language_group).await?;
    let mut token = None;
    for course in courses {
        token = Some(authorize(conn, action, Some(user_id), Res::Course(course.id)).await?);
    }
    match token {
        Some(token) => Ok(token),
        None => Ok(authorize(
            conn,
            Act::Administrate,
            Some(user_id),
            Res::GlobalPermissions,
        )
        .await?),
    }
}

/// The link, if the user has the right to `action` on what it opens.
async fn get_authorized_link(
    conn: &mut PgConnection,
    action: Act,
    user_id: Uuid,
    id: Uuid,
) -> Result<(AuthorizationToken, LtiPlatformResourceLink), ControllerError> {
    let link = lti_platform_resource_links::get_by_id(conn, id).await?;
    let content = ScoredContent::of_target(conn, link.target).await?;
    let token = authorize_content(conn, action, user_id, content).await?;
    Ok((token, link))
}

/**
GET `/api/v0/main-frontend/lti/score-deliveries/exams/:exam_id` - The links that open the exam, and the name and score of each learner who has opened one.
*/
#[utoipa::path(
    get,
    path = "/exams/{exam_id}",
    operation_id = "getExamLtiScores",
    tag = "lti",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Links and learners' scores", body = ExamLtiScores)
    )
)]
#[instrument(skip(pool))]
async fn get_exam_lti_scores(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<ExamLtiScores>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    let scores = get_exam_scores(&mut conn, *exam_id).await?;
    token.authorized_ok(web::Json(scores))
}

/// Asks for the same right as sending the scores of the links again.
async fn get_authorized_link_scores(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<(AuthorizationToken, Vec<CourseLinkScores>), ControllerError> {
    let language_group = models::courses::get_course_language_group_id(conn, course_id).await?;
    let content = Some(ScoredContent::Course { language_group });
    let token = authorize_content(conn, Act::Teach, user_id, content).await?;
    let links = course_link_scores::get_by_course(conn, course_id, language_group).await?;
    Ok((token, links))
}

/**
GET `/api/v0/main-frontend/lti/score-deliveries/courses/:course_id` - The platform links that scores of the course are sent through, with how many learners' scores wait or were given up.

Covers every language version, so it requires the right to teach all of them.
*/
#[utoipa::path(
    get,
    path = "/courses/{course_id}",
    operation_id = "getCourseLtiLinkScores",
    tag = "lti",
    params(
        ("course_id" = Uuid, Path, description = "Course id")
    ),
    responses(
        (status = 200, description = "Links and learner counts", body = Vec<CourseLinkScores>)
    )
)]
#[instrument(skip(pool))]
async fn get_course_link_scores(
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<CourseLinkScores>>> {
    let mut conn = pool.acquire().await?;
    let (token, links) = get_authorized_link_scores(&mut conn, user.id, *course_id).await?;
    token.authorized_ok(web::Json(links))
}

/**
POST `/api/v0/main-frontend/lti/score-deliveries/resource-links/:id/resend` - Queues the scores of everyone who has opened the link, or of one of them, to be sent again.
*/
#[utoipa::path(
    post,
    path = "/resource-links/{id}/resend",
    operation_id = "resendLtiScores",
    tag = "lti",
    params(
        ("id" = Uuid, Path, description = "Id of the platform resource link")
    ),
    request_body = ResendLtiScoresPayload,
    responses(
        (status = 200, description = "Scores queued")
    )
)]
#[instrument(skip(pool))]
async fn resend_scores(
    pool: web::Data<PgPool>,
    id: web::Path<Uuid>,
    payload: web::Json<ResendLtiScoresPayload>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let (token, link) = get_authorized_link(&mut conn, Act::Teach, user.id, *id).await?;
    let mut tx = conn.begin().await?;
    lti_platform_resource_links::send_scores_again(&mut tx, link.id, payload.user_id).await?;
    tx.commit().await?;
    token.authorized_ok(web::Json(()))
}

/// Does nothing if the scores are as asked already. Checks no permissions.
async fn set_stopped(
    conn: &mut PgConnection,
    user_id: Uuid,
    link: &LtiPlatformResourceLink,
    is_stopped: bool,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    let is_changed =
        lti_platform_resource_links::set_scores_stopped(&mut tx, link.id, is_stopped).await?;
    if is_changed {
        let deployment =
            lti_platform_deployments::get_by_id(&mut tx, link.lti_platform_deployment_id).await?;
        record_change(
            &mut tx,
            user_id,
            link.target,
            deployment.lti_platform_registration_id,
            detail_of(is_stopped, link),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/**
PUT `/api/v0/main-frontend/lti/score-deliveries/resource-links/:id/stopped` - Stops the scores of the link, or starts them again. Starting looks at the scores of everyone who has opened it.

Requires the right to edit what the link opens, in every language version.
*/
#[utoipa::path(
    put,
    path = "/resource-links/{id}/stopped",
    operation_id = "setLtiScoresStopped",
    tag = "lti",
    params(
        ("id" = Uuid, Path, description = "Id of the platform resource link")
    ),
    request_body = SetLtiScoresStoppedPayload,
    responses(
        (status = 200, description = "Scores stopped or started")
    )
)]
#[instrument(skip(pool))]
async fn set_scores_stopped(
    pool: web::Data<PgPool>,
    id: web::Path<Uuid>,
    payload: web::Json<SetLtiScoresStoppedPayload>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let (token, link) = get_authorized_link(&mut conn, Act::Edit, user.id, *id).await?;
    set_stopped(&mut conn, user.id, &link, payload.is_stopped).await?;
    token.authorized_ok(web::Json(()))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/exams/{exam_id}", web::get().to(get_exam_lti_scores))
        .route(
            "/courses/{course_id}",
            web::get().to(get_course_link_scores),
        )
        .route("/resource-links/{id}/resend", web::post().to(resend_scores))
        .route(
            "/resource-links/{id}/stopped",
            web::put().to(set_scores_stopped),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::lti::TestApp;
    use crate::test_helper::*;
    use actix_web::http::StatusCode;
    use actix_web::test::TestRequest;
    use models::lti::lti_exam_publications;
    use models::lti::lti_launches::{self, LtiLaunchFilters};
    use models::lti::lti_platform_resource_links::{LtiLineItemProblem, LtiLineItemStatus};
    use models::lti::lti_score_changes::{self, ScoreChangeKind};
    use models::lti::target::{CourseContent, LtiTarget};
    use models::roles::{RoleDomain, UserRole};
    use models::test_helper::{
        insert_lti_platform_registration, insert_lti_platform_resource_link, insert_lti_test_exam,
        insert_opened_lti_platform_link, make_language_version, take_lti_link_score_changes,
    };

    async fn is_allowed(conn: &mut PgConnection, action: Act, user: Uuid, link: Uuid) -> bool {
        match get_authorized_link(conn, action, user, link).await {
            Ok(_) => true,
            Err(err) => {
                assert!(matches!(err.error_type(), ControllerErrorType::Forbidden));
                false
            }
        }
    }

    #[actix_web::test]
    async fn only_staff_of_what_a_link_opens_may_send_again_or_stop() {
        insert_data!(:tx, user: outsider, :org, :course, instance: _instance, :course_module, chapter: chapter);
        insert_data!(tx: tx, user: outsider, org: org; course: translation);
        insert_data!(tx: tx; user: exam_teacher);
        insert_data!(tx: tx; user: course_teacher);
        insert_data!(tx: tx; user: teacher_of_one);
        insert_data!(tx: tx; user: reviewer);
        insert_data!(tx: tx; user: global_teacher);
        insert_data!(tx: tx; user: admin);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = insert_lti_test_exam(conn, org).await;
        for (user, role, domain) in [
            (exam_teacher, UserRole::Teacher, RoleDomain::Exam(exam)),
            (
                course_teacher,
                UserRole::Teacher,
                RoleDomain::Course(course),
            ),
            (
                course_teacher,
                UserRole::Teacher,
                RoleDomain::Course(translation),
            ),
            (
                teacher_of_one,
                UserRole::Teacher,
                RoleDomain::Course(course),
            ),
            (reviewer, UserRole::Reviewer, RoleDomain::Course(course)),
            (
                reviewer,
                UserRole::Reviewer,
                RoleDomain::Course(translation),
            ),
            (reviewer, UserRole::Reviewer, RoleDomain::Exam(exam)),
            (global_teacher, UserRole::Teacher, RoleDomain::Global),
            (admin, UserRole::Admin, RoleDomain::Global),
        ] {
            models::roles::insert(conn, user, role, domain)
                .await
                .unwrap();
        }
        let group = make_language_version(conn, course, translation, "fi").await;
        let platform = insert_lti_platform_registration(conn).await.id;
        for (target, teacher) in [
            (LtiTarget::Exam(exam), Some(exam_teacher)),
            (
                LtiTarget::Content(CourseContent::Course {
                    language_group: group,
                }),
                Some(course_teacher),
            ),
            (
                LtiTarget::Content(CourseContent::Chapter(chapter)),
                Some(course_teacher),
            ),
            // Content that is gone.
            (
                LtiTarget::Content(CourseContent::Page(Uuid::new_v4())),
                None,
            ),
        ] {
            let link = insert_lti_platform_resource_link(conn, platform, target)
                .await
                .id;
            for action in [Act::Teach, Act::Edit] {
                for user in [
                    outsider,
                    exam_teacher,
                    course_teacher,
                    teacher_of_one,
                    reviewer,
                    global_teacher,
                    admin,
                ] {
                    let expected = user == admin
                        || teacher == Some(user)
                        || (user == global_teacher && teacher.is_some());
                    let allowed = is_allowed(conn, action, user, link).await;
                    assert_eq!(allowed, expected, "{target} {action:?}");
                }
            }
        }
    }

    #[actix_web::test]
    async fn stopping_and_starting_a_link_is_logged_once() {
        insert_data!(:tx, :user, :org);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = insert_lti_test_exam(conn, org).await;
        let platform = insert_lti_platform_registration(conn).await.id;
        let id = insert_lti_platform_resource_link(conn, platform, LtiTarget::Exam(exam))
            .await
            .id;
        lti_platform_resource_links::edit_for_testing(conn, id, |it| {
            it.context_title = Some("Algebra".to_string());
        })
        .await
        .unwrap();
        let link = lti_platform_resource_links::get_by_id(conn, id)
            .await
            .unwrap();
        for is_stopped in [true, true, false, false] {
            set_stopped(conn, user, &link, is_stopped).await.unwrap();
            let links = exam_scores::get_links(conn, exam).await.unwrap();
            assert_eq!(links[0].scores_stopped_at.is_some(), is_stopped);
        }
        // Everyone's scores are looked at after the start.
        let noted = take_lti_link_score_changes(conn, id).await;
        assert_eq!(noted, [ScoreChangeKind::Changed]);
        let filters = LtiLaunchFilters {
            registration_id: Some(platform),
            ..Default::default()
        };
        let mut logged: Vec<_> = lti_launches::get_page(conn, &filters, 10, 0)
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.user_id, row.target, row.error_detail.unwrap()))
            .collect();
        logged.sort_by_key(|(_, _, detail)| detail.contains("again"));
        let expected = ["stopped", "sent again"].map(|change| {
            (
                Some(user),
                Some(LtiTarget::Exam(exam).to_string()),
                format!("scores to a course on the platform {change}: Algebra"),
            )
        });
        assert_eq!(logged, expected);
    }

    #[actix_web::test]
    async fn only_teachers_of_every_language_version_see_the_course_links() {
        insert_data!(:tx, user: learner, :org, :course);
        insert_data!(tx: tx, user: learner, org: org; course: translation);
        insert_data!(tx: tx; user: teacher_of_one);
        insert_data!(tx: tx; user: teacher_of_all);
        let group = make_language_version(tx.as_mut(), course, translation, "fi").await;
        for (user, course) in [
            (teacher_of_one, course),
            (teacher_of_all, course),
            (teacher_of_all, translation),
        ] {
            models::roles::insert(
                tx.as_mut(),
                user,
                UserRole::Teacher,
                RoleDomain::Course(course),
            )
            .await
            .unwrap();
        }
        let registration = models::test_helper::insert_lti_platform_registration(tx.as_mut()).await;
        models::lti::lti_course_publications::publish(tx.as_mut(), group, registration.id, true)
            .await
            .unwrap();
        let link = models::test_helper::insert_lti_platform_resource_link(
            tx.as_mut(),
            registration.id,
            LtiTarget::Content(CourseContent::Course {
                language_group: group,
            }),
        )
        .await;
        for course in [course, translation] {
            for user in [learner, teacher_of_one] {
                let refused = get_authorized_link_scores(tx.as_mut(), user, course).await;
                assert!(matches!(
                    refused.unwrap_err().error_type(),
                    ControllerErrorType::Forbidden
                ));
            }
            let (_, links) = get_authorized_link_scores(tx.as_mut(), teacher_of_all, course)
                .await
                .unwrap();
            assert_eq!(links.len(), 1);
            assert_eq!(links[0].resource_link_id, link.id);
        }
    }

    #[actix_web::test]
    async fn only_those_who_may_see_the_exams_results_get_its_learners() {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org);
        insert_data!(tx: tx; user: teacher);
        insert_data!(tx: tx; user: reviewer);
        insert_data!(tx: tx; user: other_teacher);
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let other_exam = insert_lti_test_exam(tx.as_mut(), org).await;
        for (user, role, exam) in [
            (teacher, UserRole::Teacher, exam),
            (reviewer, UserRole::Reviewer, exam),
            (other_teacher, UserRole::Teacher, other_exam),
        ] {
            models::roles::insert(tx.as_mut(), user, role, RoleDomain::Exam(exam))
                .await
                .unwrap();
        }
        models::user_details::update_user_name(tx.as_mut(), user, "Ada", "Lovelace")
            .await
            .unwrap();
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let target = LtiTarget::Exam(exam);
        let link = insert_opened_lti_platform_link(tx.as_mut(), platform, target, &[user]).await;
        lti_score_changes::link_changed(tx.as_mut(), link, None, ScoreChangeKind::Changed)
            .await
            .unwrap();
        lti_score_changes::merge(tx.as_mut(), platform)
            .await
            .unwrap();
        tx.commit().await;

        let app = TestApp::new().await;
        for (viewer, status) in [
            (Some(teacher), StatusCode::OK),
            (Some(reviewer), StatusCode::FORBIDDEN),
            (Some(other_teacher), StatusCode::FORBIDDEN),
            (Some(user), StatusCode::FORBIDDEN),
            (None, StatusCode::UNAUTHORIZED),
        ] {
            let browser = match viewer {
                Some(viewer) => app.browser(viewer).await,
                None => app.guest(),
            };
            let uri = format!("/api/v0/main-frontend/lti/score-deliveries/exams/{exam}");
            let answer = browser.send(TestRequest::get().uri(&uri)).await;
            assert_eq!(answer.status, status);
            let body = answer.body;
            for personal in ["Ada", "Lovelace", "@example.com"] {
                assert_eq!(body.contains(personal), status == StatusCode::OK, "{body}");
            }
        }
    }

    #[actix_web::test]
    async fn a_score_tells_why_it_waits_only_if_its_link_sends() {
        insert_data!(:tx, :user, :org);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = insert_lti_test_exam(conn, org).await;
        let target = LtiTarget::Exam(exam);
        let mut links = Vec::new();
        for grade_sync in [true, false] {
            let platform = insert_lti_platform_registration(conn).await.id;
            let link = insert_opened_lti_platform_link(conn, platform, target, &[user]).await;
            lti_exam_publications::upsert(conn, exam, platform, grade_sync)
                .await
                .unwrap();
            let changed = ScoreChangeKind::Changed;
            lti_score_changes::link_changed(conn, link, None, changed)
                .await
                .unwrap();
            lti_score_changes::merge(conn, platform).await.unwrap();
            links.push(link);
        }
        lti_platform_resource_links::edit_for_testing(conn, links[0], |it| {
            it.line_item_url = None;
            it.named_line_item_url = Some("x".to_string());
            it.line_item_problem = Some(LtiLineItemProblem::AnotherLink);
        })
        .await
        .unwrap();
        let found = get_exam_scores(conn, exam).await.unwrap();
        for (index, id) in links.into_iter().enumerate() {
            let link = found
                .links
                .iter()
                .find(|link| link.resource_link_id == id)
                .unwrap();
            let score = found
                .scores
                .iter()
                .find(|score| score.score.resource_link_id == id)
                .unwrap();
            assert_eq!(score.score.status, LtiScoreStatus::Waiting);
            let expected = if index == 0 {
                (
                    LtiLineItemStatus::Named,
                    Some(LtiLineItemProblem::AnotherLink),
                    Some(ExamHoldReason::NoEndTime),
                )
            } else {
                (LtiLineItemStatus::Confirmed, None, None)
            };
            let seen = (link.line_item, link.line_item_problem, score.hold_reason);
            assert_eq!(seen, expected);
        }
    }
}
