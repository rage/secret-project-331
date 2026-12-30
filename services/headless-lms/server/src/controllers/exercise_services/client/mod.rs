/*!
Handlers for `/api/v0/exercise-services/client`.

A generic native-client API for exercise services: over plain HTTP it plays the role an
exercise service's in-browser IFrame plays on the web (download a stub, edit locally,
submit, poll grading, review old submissions). Specs and answers stay opaque plugin-owned
blobs the host only forwards.

Which services this API serves is not hardcoded: an exercise service is served exactly when it
declares `supports_native_client` in its service info. The course/exercise queries filter on that
capability, and submit rejects a task whose service lacks it.
*/
use crate::controllers::helpers::file_uploading;
use crate::domain::answer_proof::{
    self, AnswerGate, AnswerProofs, GateLimit, HardLimit, UploadProof,
};
use crate::domain::exercise_services::token::UserFromOAuthToken;
use crate::domain::models_requests::{self, JwtKey};
use crate::prelude::*;
use actix_web::FromRequest;
use exercise_services_api as api;
use headless_lms_base::version::Version;
use headless_lms_models::errors::MessageKey;
use headless_lms_models::exercises::{ActivityProgress, GradingProgress};
use headless_lms_models::user_exercise_states::{ReviewingStage, UserExerciseState};
use headless_lms_utils::course_url::course_page_url;
use itertools::Itertools;
use models::CourseOrExamId;
use models::chapters::DatabaseChapter;
use models::exercise_answer_snapshots::{ExerciseAnswerSnapshot, SnapshotPurpose};
use models::exercise_slide_submissions::UserExerciseSlideSubmissionWithGrading;
use models::exercise_task_submissions::AnswerKind;
use models::library::grading::{StudentExerciseSlideSubmission, StudentExerciseTaskSubmission};
use std::collections::{HashMap, HashSet};
use std::future::{Ready, ready};
use std::time::Duration;
use utoipa::{IntoParams, OpenApi};

mod access;
mod exams;
mod progress;
mod submissions;

use access::*;
use exams::*;
use progress::*;
use submissions::*;

#[derive(OpenApi)]
#[openapi(
    paths(
        get_current_user,
        get_courses,
        get_course,
        get_course_exercises,
        get_course_progress,
        get_exams,
        get_exam_exercises,
        get_exercise,
        get_answer_challenge,
        upload_exercise_files,
        submit_exercise,
        create_answer_paste,
        create_answer_backup,
        get_submission_grading,
        get_exercise_submissions,
        download_submission,
        share_submission
    ),
    components(schemas(
        api::ExerciseSlideSubmission,
        api::ExerciseSlideSubmissionListItem,
        api::SubmissionKind,
        api::AnswerBackupResult,
        api::AnswerFile,
        api::AnswerKind,
        api::UploadedFiles,
        api::SubmissionFiles,
        api::CourseProgress,
        api::ExerciseProgress,
        api::ClosedChapter,
        api::ExerciseStanding,
        api::Exam,
        api::ReviewingStage,
        api::TeacherReview,
        api::TeacherDecision,
        api::PasteResult,
        api::AnswerChallenge,
        api::AnswerChallengeKind,
        api::Slowdown,
        api::SlowdownReason,
        crate::domain::error::ApiErrorResponse
    ))
)]
pub(crate) struct ExerciseServicesClientRoutesApiDoc;

/// Graded submits per user: each starts a grading run in a sandbox.
const SUBMIT_LIMIT: HardLimit = HardLimit {
    name: "client-submit",
    windows: &[
        (Duration::from_secs(60), 10),
        (Duration::from_secs(60 * 60), 200),
    ],
};

struct SubmitLimit;

impl GateLimit for SubmitLimit {
    const LIMIT: Option<&'static HardLimit> = Some(&SUBMIT_LIMIT);
}

/// File uploads per user, each up to the upload size limit; a challenge stays usable for uploads
/// until an answer spends it, so the proof alone does not bound them.
const UPLOAD_LIMIT: HardLimit = HardLimit {
    name: "client-upload",
    windows: &[
        (Duration::from_secs(60), 20),
        (Duration::from_secs(60 * 60), 400),
    ],
};

struct UploadLimit;

impl GateLimit for UploadLimit {
    const LIMIT: Option<&'static HardLimit> = Some(&UPLOAD_LIMIT);
}

/// The oldest client that solves answer challenges; older ones cannot store answers at all, so
/// they get 426 whatever `EXERCISE_SERVICES_CLIENT_MINIMUM_VERSION` says.
const MINIMUM_ANSWER_PROOF_CLIENT_VERSION: Version = Version(0, 47, 0);

/// Header a client sends to advertise its version, e.g. `0.39.4`.
const CLIENT_VERSION_HEADER: &str = "X-Client-Version";

/// Rejects clients older than `minimum` with `426 Upgrade Required`. A missing or unparseable
/// client version counts as obsolete.
fn check_client_version(
    client_version: Option<&str>,
    minimum: Version,
) -> Result<(), ControllerError> {
    if client_version
        .and_then(Version::parse)
        .is_some_and(|client| client >= minimum)
    {
        return Ok(());
    }
    Err(controller_err!(
        UpgradeRequired,
        format!("This client is obsolete; update it to version {minimum} or newer.")
    ))
}

/// Extractor guarding every client route: reads `X-Client-Version` and rejects clients older than
/// [`ApplicationConfiguration::exercise_services_client_minimum_version`] or
/// [`MINIMUM_ANSWER_PROOF_CLIENT_VERSION`], whichever is newer, before the handler runs. Yields no
/// data; its presence applies the check.
#[derive(Debug)]
pub struct SupportedClient;

impl FromRequest for SupportedClient {
    type Error = ControllerError;
    type Future = Ready<Result<Self, ControllerError>>;

    fn from_request(req: &HttpRequest, _payload: &mut actix_http::Payload) -> Self::Future {
        let Some(app_conf) = req.app_data::<web::Data<ApplicationConfiguration>>() else {
            return ready(Err(controller_err!(
                InternalServerError,
                "Missing application configuration".to_string()
            )));
        };
        let client_version = req
            .headers()
            .get(CLIENT_VERSION_HEADER)
            .and_then(|value| value.to_str().ok());
        let minimum = app_conf
            .exercise_services_client_minimum_version
            .map_or(MINIMUM_ANSWER_PROOF_CLIENT_VERSION, |configured| {
                configured.max(MINIMUM_ANSWER_PROOF_CLIENT_VERSION)
            });
        ready(check_client_version(client_version, minimum).map(|()| Self))
    }
}

/**
 * GET /api/v0/exercise-services/client/me
 *
 * Returns the user the bearer token acts for.
 */
#[utoipa::path(
    get,
    path = "/me",
    operation_id = "getClientCurrentUser",
    tag = "exercise-services-client",
    security(("bearer_auth" = [])),
    params(
        ("X-Client-Version" = Option<String>, Header, description = "Client version; clients older than 0.47.0, or sending none, get 426")
    ),
    responses(
        (status = 200, description = "The user the token acts for", body = api::CurrentUser),
        (status = 401, description = "The bearer token is missing or was rejected", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The token lacks the `exercise-services` scope (message_key `insufficient_scope`)", body = crate::domain::error::ApiErrorResponse),
        (status = 426, description = "The client is obsolete and must be upgraded", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all)]
async fn get_current_user(
    pool: web::Data<PgPool>,
    user: UserFromOAuthToken,
    _client: SupportedClient,
) -> ControllerResult<web::Json<api::CurrentUser>> {
    let mut conn = pool.acquire().await?;
    // Every token may name its own user.
    let token = skip_authorize();
    let details = models::user_details::get_user_details_by_user_id(&mut conn, user.id)
        .await
        .optional()?;
    let name = details.as_ref().and_then(|d| {
        models::user_details::full_name(d.first_name.as_deref(), d.last_name.as_deref())
    });
    token.authorized_ok(web::Json(api::CurrentUser {
        id: user.id,
        name,
        email: details.map(|d| d.email),
    }))
}

/**
 * GET /api/v0/exercise-services/client/courses
 *
 * Returns the courses that the user is currently enrolled on, or teaches or assists on, that contain
 * exercises this client can be served.
 */
#[utoipa::path(
    get,
    path = "/courses",
    operation_id = "getClientCourses",
    tag = "exercise-services-client",
    security(("bearer_auth" = [])),
    params(
        ("X-Client-Version" = Option<String>, Header, description = "Client version; clients older than 0.47.0, or sending none, get 426")
    ),
    responses(
        (status = 200, description = "The courses the user is enrolled on or teaches that contain client-servable exercises", body = Vec<api::Course>),
        (status = 401, description = "The bearer token is missing or was rejected", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The token lacks the `exercise-services` scope (message_key `insufficient_scope`)", body = crate::domain::error::ApiErrorResponse),
        (status = 426, description = "The client is obsolete and must be upgraded", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all)]
async fn get_courses(
    pool: web::Data<PgPool>,
    user: UserFromOAuthToken,
    app_conf: web::Data<ApplicationConfiguration>,
    _client: SupportedClient,
) -> ControllerResult<web::Json<Vec<api::Course>>> {
    let mut conn = pool.acquire().await?;

    let capable_slugs = native_client_capable_slugs(&mut conn).await?;
    let courses =
        models::courses::get_client_courses_with_exercise_types(&mut conn, user.id, &capable_slugs)
            .await?
            .into_iter()
            .map(|course| to_api_course(course, &app_conf.base_url))
            .collect();

    // The query lists only courses the user is enrolled on or teaches.
    let token = skip_authorize();
    token.authorized_ok(web::Json(courses))
}

/// The client form of a course the user is enrolled on or teaches.
fn to_api_course(course: models::courses::ClientCourse, base_url: &str) -> api::Course {
    api::Course {
        url: course_page_url(base_url, &course.organization_slug, &course.slug, ""),
        moved_to_course_id: course
            .current_course_id
            .filter(|current| *current != course.id),
        id: course.id,
        slug: course.slug,
        name: course.name,
        description: course.description,
        organization_name: course.organization_name,
        ai_policy: to_api_ai_policy(course.ai_policy),
        language_code: Some(course.language_code),
        language_group_id: Some(course.course_language_group_id),
        closed_at: course.closed_at,
        successor_course_id: course.closed_course_successor_id,
        is_enrolled: Some(course.is_enrolled),
        is_staff: course.is_staff,
        exercise_numbering: to_api_exercise_numbering(course.exercise_numbering),
    }
}

/**
 * GET /api/v0/exercise-services/client/courses/:id
 *
 * Returns the course with the given id.
 */
#[utoipa::path(
    get,
    path = "/courses/{id}",
    operation_id = "getClientCourse",
    tag = "exercise-services-client",
    security(("bearer_auth" = [])),
    params(
        ("id" = Uuid, Path, description = "Course id"),
        ("X-Client-Version" = Option<String>, Header, description = "Client version; clients older than 0.47.0, or sending none, get 426")
    ),
    responses(
        (status = 200, description = "The requested course", body = api::Course),
        (status = 401, description = "The bearer token is missing or was rejected", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The token lacks the `exercise-services` scope (message_key `insufficient_scope`), or the user may not view this course (`no_access`)", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No course with the given id exists", body = crate::domain::error::ApiErrorResponse),
        (status = 426, description = "The client is obsolete and must be upgraded", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(course = ?course))]
async fn get_course(
    pool: web::Data<PgPool>,
    user: UserFromOAuthToken,
    course: web::Path<Uuid>,
    app_conf: web::Data<ApplicationConfiguration>,
    _client: SupportedClient,
) -> ControllerResult<web::Json<api::Course>> {
    let mut conn = pool.acquire().await?;
    let course = models::courses::get_course(&mut conn, *course).await?;
    let token = authorize_course_access(&mut conn, user.id, course.id).await?;

    let org = models::organizations::get_organization(&mut conn, course.organization_id).await?;
    let current_course_id = models::user_course_settings::get_user_course_settings_by_course_id(
        &mut conn, user.id, course.id,
    )
    .await?
    .map(|settings| settings.current_course_id);
    let is_enrolled = !models::course_instance_enrollments::get_by_user_id_and_course_ids(
        &mut conn,
        user.id,
        &[course.id],
    )
    .await?
    .is_empty();
    let is_staff = is_course_staff(&mut conn, user.id, course.id).await?;
    let course = to_api_course(
        models::courses::ClientCourse {
            id: course.id,
            slug: course.slug,
            name: course.name,
            description: course.description,
            ai_policy: course.ai_policy,
            exercise_numbering: course.exercise_numbering,
            language_code: course.language_code,
            course_language_group_id: course.course_language_group_id,
            closed_at: course.closed_at,
            closed_course_successor_id: course.closed_course_successor_id,
            organization_name: org.name,
            organization_slug: org.slug,
            current_course_id,
            is_enrolled,
            is_staff,
        },
        &app_conf.base_url,
    );

    token.authorized_ok(web::Json(course))
}

fn to_api_ai_policy(policy: models::courses::CourseAiPolicy) -> api::CourseAiPolicy {
    use models::courses::CourseAiPolicy as Db;
    match policy {
        Db::NotSet => api::CourseAiPolicy::NotSet,
        Db::NoAi => api::CourseAiPolicy::NoAi,
        Db::PlanningOnly => api::CourseAiPolicy::PlanningOnly,
        Db::Limited => api::CourseAiPolicy::Limited,
        Db::FullUse => api::CourseAiPolicy::FullUse,
        Db::Required => api::CourseAiPolicy::Required,
    }
}

fn to_api_exercise_numbering(
    numbering: models::courses::ExerciseNumbering,
) -> api::ExerciseNumbering {
    use models::courses::ExerciseNumbering as Db;
    match numbering {
        Db::PerChapter => api::ExerciseNumbering::PerChapter,
        Db::CourseWide => api::ExerciseNumbering::CourseWide,
        Db::Off => api::ExerciseNumbering::Off,
    }
}

/**
 * GET /api/v0/exercise-services/client/courses/:id/exercises
 *
 * Returns the user's exercise slides for the given course, in the order of the course material:
 * by chapter, then by page, then by position on the page.
 * Does not return anything for chapters which are not open yet, unless the user may view them
 * before they open.
 * Selects slides for exercises with no slide selected yet.
 * Only returns slides all of whose tasks' exercise services can serve this client.
 */
#[utoipa::path(
    get,
    path = "/courses/{id}/exercises",
    operation_id = "getClientCourseExercises",
    tag = "exercise-services-client",
    security(("bearer_auth" = [])),
    params(
        ("id" = Uuid, Path, description = "Course id"),
        ("X-Client-Version" = Option<String>, Header, description = "Client version; clients older than 0.47.0, or sending none, get 426")
    ),
    responses(
        (status = 200, description = "The user's client-servable exercise slides for open chapters", body = Vec<api::ExerciseSlide>),
        (status = 401, description = "The bearer token is missing or was rejected", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The token lacks the `exercise-services` scope (message_key `insufficient_scope`), or the user may not view this course (`no_access`)", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No course with the given id exists", body = crate::domain::error::ApiErrorResponse),
        (status = 426, description = "The client is obsolete and must be upgraded", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(course = ?course))]
async fn get_course_exercises(
    pool: web::Data<PgPool>,
    user: UserFromOAuthToken,
    course: web::Path<Uuid>,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
    _client: SupportedClient,
) -> ControllerResult<web::Json<Vec<api::ExerciseSlide>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_course_access(&mut conn, user.id, *course).await?;

    let capable_slugs = native_client_capable_slugs(&mut conn).await?;
    let mut slides = Vec::new();
    let CourseChapters {
        open: open_chapters,
        closed: closed_chapters,
    } = course_chapters(&mut conn, user.id, *course).await?;

    let course = models::courses::get_course(&mut conn, *course).await?;
    let all_chapters: Vec<&DatabaseChapter> =
        open_chapters.values().chain(&closed_chapters).collect();
    let locking = chapter_locking(&mut conn, user.id, &course, Some(&all_chapters)).await?;
    let organization =
        models::organizations::get_organization(&mut conn, course.organization_id).await?;
    let pages = models::pages::get_page_placements_by_course_id(&mut conn, course.id).await?;
    let page_order_numbers: HashMap<Uuid, i32> = pages
        .iter()
        .map(|page| (page.id, page.order_number))
        .collect();
    let hidden_page_ids: HashSet<Uuid> = pages
        .iter()
        .filter(|page| page.hidden)
        .map(|page| page.id)
        .collect();
    let page_url_paths: HashMap<Uuid, String> = pages
        .into_iter()
        .map(|page| (page.id, page.url_path))
        .collect();
    let open_chapter_exercises: Vec<_> =
        models::exercises::get_exercises_by_course_id(&mut conn, course.id)
            .await?
            .into_iter()
            .filter(|e| {
                e.chapter_id
                    .map(|ci| open_chapters.contains_key(&ci))
                    .unwrap_or_default()
            })
            .collect();
    let open_exercise_ids: Vec<Uuid> = open_chapter_exercises.iter().map(|e| e.id).collect();
    // Counted down as exercises are served; what is left is what the list leaves out.
    let mut unserved_counts: HashMap<Uuid, i32> = HashMap::new();
    for exercise in &open_chapter_exercises {
        if let Some(chapter_id) = exercise.chapter_id
            && !hidden_page_ids.contains(&exercise.page_id)
        {
            *unserved_counts.entry(chapter_id).or_default() += 1;
        }
    }
    let capable_exercise_ids =
        client_capable_exercise_ids(&mut conn, &open_exercise_ids, &capable_slugs).await?;
    let mut exercises: Vec<_> = open_chapter_exercises
        .into_iter()
        .filter(|e| capable_exercise_ids.contains(&e.id))
        .collect();
    sort_in_material_order(&mut exercises, &open_chapters, &page_order_numbers);
    let model_solution_gate = ModelSolutionGate::load(&mut conn, user.id, course.id).await?;
    let numbers = models::exercise_numbers::get_exercise_numbers(
        &mut conn,
        course.id,
        course.exercise_numbering,
    )
    .await?;
    let exercise_ids: Vec<Uuid> = exercises.iter().map(|e| e.id).collect();
    let states = models::user_exercise_states::get_all_for_user_and_course_or_exam(
        &mut conn,
        user.id,
        CourseOrExamId::Course(course.id),
    )
    .await?;
    let scores: HashMap<Uuid, f32> = states
        .iter()
        .filter_map(|state| Some((state.exercise_id, state.score_given?)))
        .collect();
    let mut slide_submission_counts =
        models::exercise_slide_submissions::get_exercise_slide_submission_counts_for_exercises_user(
            &mut conn,
            &exercise_ids,
            CourseOrExamId::Course(course.id),
            user.id,
        )
        .await?;
    let mut user_slides = user_course_exercise_slides(
        &mut conn,
        user.id,
        course.id,
        &states,
        &exercises,
        &capable_slugs,
        file_store.as_ref(),
        app_conf.as_ref(),
    )
    .await?;
    let mut served = Vec::new();
    for exercise in exercises {
        let Some(slide) = user_slides.remove(&exercise.id) else {
            continue;
        };
        if slide.tasks.is_empty() {
            continue;
        }
        if let Some(chapter_id) = exercise.chapter_id
            && !hidden_page_ids.contains(&exercise.page_id)
            && let Some(count) = unserved_counts.get_mut(&chapter_id)
        {
            *count -= 1;
        }
        served.push((exercise, slide));
    }
    for (exercise, slide) in served {
        let chapter = exercise.chapter_id.and_then(|id| open_chapters.get(&id));
        let deadline = exercise.effective_deadline(chapter.and_then(|c| c.deadline));
        let slide_submission_count = slide_submission_counts
            .get_mut(&exercise.id)
            .and_then(|counts| counts.remove(&slide.id))
            .unwrap_or(0);
        let model_solution_revealed = slide.has_model_solution
            && model_solution_gate.reveals(
                &exercise,
                deadline,
                scores.get(&exercise.id).copied().unwrap_or(0.0),
                slide_submission_count,
            );
        slides.push(api::ExerciseSlide {
            slide_id: slide.id,
            exercise_id: exercise.id,
            course_id: course.id,
            exam_id: None,
            exercise_name: exercise.name,
            exercise_order_number: exercise.order_number,
            deadline,
            tasks: slide.tasks,
            page_url: page_url_paths.get(&exercise.page_id).and_then(|url_path| {
                course_page_url(
                    &app_conf.base_url,
                    &organization.slug,
                    &course.slug,
                    url_path,
                )
            }),
            chapter: chapter.map(|c| api::ExerciseChapter {
                unserved_exercise_count: unserved_counts.get(&c.id).copied(),
                ..exercise_chapter(c, &locking)
            }),
            model_solution_revealed,
            exercise_number: numbers.get(exercise.id).map(|n| n.number),
        });
    }

    token.authorized_ok(web::Json(slides))
}

/// The slide a course exercise shows the user, with its tasks in the client shape; no tasks when
/// the client cannot answer it.
struct UserSlide {
    id: Uuid,
    tasks: Vec<api::ExerciseTask>,
    has_model_solution: bool,
}

/// The slide each of the course's `exercises` shows the user, the one
/// [`models::exercises::get_or_select_exercise_slide`] picks, keyed by exercise id. Model solutions
/// are stripped; `ExerciseSlide.model_solution_revealed` says whether `get_exercise` serves them.
///
/// A slide already selected for the user, or an exercise's only slide, is read from stored rows; an
/// only slide is stored as the selection of a user enrolled on this course, because submitting
/// needs a selection and the client submits straight from this list. Only an exercise with several
/// slides and none selected goes through `get_or_select_exercise_slide`, which stores a random pick
/// for an enrolled user so the course material shows them the same slide. A user with no settings
/// for the course goes through it too, and is refused there. `states` are the user's exercise
/// states on the course.
#[allow(clippy::too_many_arguments)]
async fn user_course_exercise_slides(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    states: &[models::user_exercise_states::UserExerciseState],
    exercises: &[models::exercises::Exercise],
    capable_slugs: &[String],
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<HashMap<Uuid, UserSlide>> {
    let exercise_ids: Vec<Uuid> = exercises.iter().map(|e| e.id).collect();
    let course_settings = models::user_course_settings::get_user_course_settings_by_course_id(
        conn, user_id, course_id,
    )
    .await?;
    let has_course_settings = course_settings.is_some();
    let is_enrolled_on_course = course_settings.is_some_and(|s| s.current_course_id == course_id);
    let selected_slides: HashMap<Uuid, Uuid> = if has_course_settings {
        states
            .iter()
            .filter_map(|state| Some((state.exercise_id, state.selected_exercise_slide_id?)))
            .collect()
    } else {
        HashMap::new()
    };
    let slide_ids_by_exercise =
        models::exercise_slides::get_exercise_slides_by_exercise_ids(conn, &exercise_ids)
            .await?
            .into_iter()
            .map(|slide| (slide.exercise_id, slide.id))
            .into_group_map();

    let mut known_slides: HashMap<Uuid, Uuid> = HashMap::new();
    let mut unselected = Vec::new();
    for exercise in exercises {
        let only_slide = match slide_ids_by_exercise.get(&exercise.id).map(Vec::as_slice) {
            Some([only]) => Some(*only),
            _ => None,
        };
        match (selected_slides.get(&exercise.id).copied(), only_slide) {
            (Some(slide_id), _) => {
                known_slides.insert(exercise.id, slide_id);
            }
            (None, Some(slide_id)) if has_course_settings => {
                if is_enrolled_on_course {
                    models::user_exercise_states::upsert_selected_exercise_slide_id(
                        conn,
                        user_id,
                        exercise.id,
                        Some(course_id),
                        None,
                        Some(slide_id),
                    )
                    .await?;
                }
                known_slides.insert(exercise.id, slide_id);
            }
            _ => unselected.push(exercise),
        }
    }

    let known_slide_ids: Vec<Uuid> = known_slides.values().copied().collect();
    let mut tasks_by_slide =
        models::exercise_tasks::get_exercise_tasks_by_exercise_slide_ids(conn, &known_slide_ids)
            .await?
            .into_iter()
            .into_group_map_by(|task| task.exercise_slide_id);
    let mut user_slides: HashMap<Uuid, UserSlide> = known_slides
        .into_iter()
        .map(|(exercise_id, slide_id)| {
            let tasks = tasks_by_slide.remove(&slide_id).unwrap_or_default();
            (
                exercise_id,
                UserSlide {
                    id: slide_id,
                    has_model_solution: tasks
                        .iter()
                        .any(|t| is_model_solution(t.model_solution_spec.as_ref())),
                    tasks: client_tasks_from_stored_slide(tasks, capable_slugs, false),
                },
            )
        })
        .collect();
    for exercise in unselected {
        let (slide, _) = models::exercises::get_or_select_exercise_slide(
            conn,
            Some(user_id),
            exercise,
            models_requests::fetch_service_info,
            file_store,
            app_conf,
        )
        .await?;
        user_slides.insert(
            exercise.id,
            UserSlide {
                id: slide.id,
                has_model_solution: slide
                    .exercise_tasks
                    .iter()
                    .any(|t| is_model_solution(t.model_solution_spec.as_ref())),
                tasks: client_tasks_from_slide(slide.exercise_tasks, capable_slugs, false),
            },
        );
    }
    Ok(user_slides)
}

/// Sorts a course's exercises as its material lists them: by chapter, then page, then position on
/// the page. `chapters` holds the chapters of the exercises being sorted.
fn sort_in_material_order(
    exercises: &mut [models::exercises::Exercise],
    chapters: &HashMap<Uuid, DatabaseChapter>,
    page_order_numbers: &HashMap<Uuid, i32>,
) {
    exercises.sort_by_key(|exercise| {
        (
            exercise
                .chapter_id
                .and_then(|id| chapters.get(&id))
                .map(|chapter| chapter.chapter_number),
            page_order_numbers.get(&exercise.page_id).copied(),
            exercise.order_number,
            exercise.id,
        )
    });
}

/**
 * GET /api/v0/exercise-services/client/exercises/:id
 *
 * Returns an exercise slide for the user for the given exercise.
 */
#[utoipa::path(
    get,
    path = "/exercises/{id}",
    operation_id = "getClientExercise",
    tag = "exercise-services-client",
    security(("bearer_auth" = [])),
    params(
        ("id" = Uuid, Path, description = "Exercise id"),
        ("X-Client-Version" = Option<String>, Header, description = "Client version; clients older than 0.47.0, or sending none, get 426")
    ),
    responses(
        (status = 200, description = "An exercise slide for the user, carrying only the tasks whose exercise service can serve this client", body = api::ExerciseSlide),
        (status = 401, description = "The bearer token is missing or was rejected", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The token lacks the `exercise-services` scope (message_key `insufficient_scope`), the user may not view this exercise (`no_access`), or the exercise's chapter has not opened yet (`chapter_not_open_yet`)", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No exercise with the given id exists, it belongs to an exam the user has not started or can no longer answer, or a task of its slide cannot be served to this client", body = crate::domain::error::ApiErrorResponse),
        (status = 422, description = "The user is not enrolled to this exercise's course (message_key `not_enrolled`)", body = crate::domain::error::ApiErrorResponse),
        (status = 426, description = "The client is obsolete and must be upgraded", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn get_exercise(
    pool: web::Data<PgPool>,
    user: UserFromOAuthToken,
    exercise_id: web::Path<Uuid>,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
    _client: SupportedClient,
) -> ControllerResult<web::Json<api::ExerciseSlide>> {
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;
    if let Some(exam_id) = exercise.exam_id {
        // Checked before selecting a slide, which would be stored for the user.
        let exam = answerable_exam_or_not_found(&mut conn, exam_id, user.id).await?;
        let capable_slugs = native_client_capable_slugs(&mut conn).await?;
        let slide = exam_exercise_slide(
            &mut conn,
            user.id,
            &exam,
            exercise,
            &capable_slugs,
            file_store.as_ref(),
            app_conf.as_ref(),
        )
        .await?
        .ok_or_else(|| {
            controller_err!(
                NotFound,
                "This exercise has a task this client cannot answer, so it must be answered in the exam".to_string()
            )
        })?;
        return skip_authorize().authorized_ok(web::Json(slide));
    }
    let token = authorize_exercise_access(&mut conn, user.id, &exercise).await?;
    let (exercise_slide, course_or_exam_id) = models::exercises::get_or_select_exercise_slide(
        &mut conn,
        Some(user.id),
        &exercise,
        models_requests::fetch_service_info,
        file_store.as_ref(),
        app_conf.as_ref(),
    )
    .await?;
    let course_id = match course_or_exam_id {
        Some(CourseOrExamId::Course(course_id)) => course_id,
        Some(CourseOrExamId::Exam(_)) => {
            // Exam exercises are out of scope for this API; report not found rather than
            // misdescribing it as an enrollment problem.
            return Err(controller_err!(
                NotFound,
                "This exercise belongs to an exam, which the client API does not serve".to_string()
            ));
        }
        None => {
            return Err(not_enrolled_error());
        }
    };

    let user_exercise_state = models::user_exercise_states::get_user_exercise_state_if_exists(
        &mut conn,
        user.id,
        exercise.id,
        CourseOrExamId::Course(course_id),
    )
    .await?;
    let score_given = user_exercise_state
        .and_then(|s| s.score_given)
        .unwrap_or(0.0);
    let slide_submission_counts =
        models::exercise_slide_submissions::get_exercise_slide_submission_counts_for_exercise_user(
            &mut conn,
            exercise.id,
            CourseOrExamId::Course(course_id),
            user.id,
        )
        .await?;
    let slide_submission_count = slide_submission_counts
        .get(&exercise_slide.id)
        .copied()
        .unwrap_or(0);
    let chapter = match exercise.chapter_id {
        Some(chapter_id) => Some(models::chapters::get_chapter(&mut conn, chapter_id).await?),
        None => None,
    };
    let deadline = exercise.effective_deadline(chapter.as_ref().and_then(|c| c.deadline));
    let model_solution_revealed = exercise_slide
        .exercise_tasks
        .iter()
        .any(|t| is_model_solution(t.model_solution_spec.as_ref()))
        && ModelSolutionGate::load(&mut conn, user.id, course_id)
            .await?
            .reveals(&exercise, deadline, score_given, slide_submission_count);

    // Without the capability filter this endpoint would hand out task ids belonging to services
    // that cannot serve a native client, which submit would then have to reject.
    let capable_slugs = native_client_capable_slugs(&mut conn).await?;
    let tasks = client_tasks_from_slide(
        exercise_slide.exercise_tasks,
        &capable_slugs,
        model_solution_revealed,
    );
    if tasks.is_empty() {
        return Err(controller_err!(
            NotFound,
            "This exercise has a task this client cannot answer, so it must be answered in the course material".to_string()
        ));
    }

    let course = models::courses::get_course(&mut conn, course_id).await?;
    let organization =
        models::organizations::get_organization(&mut conn, course.organization_id).await?;
    let page = models::pages::get_page(&mut conn, exercise.page_id).await?;
    let locking = if chapter.is_some() {
        chapter_locking(&mut conn, user.id, &course, None).await?
    } else {
        HashMap::new()
    };
    token.authorized_ok(web::Json(api::ExerciseSlide {
        slide_id: exercise_slide.id,
        exercise_id: exercise.id,
        course_id,
        exam_id: None,
        exercise_name: exercise.name,
        exercise_order_number: exercise.order_number,
        deadline,
        tasks,
        page_url: course_page_url(
            &app_conf.base_url,
            &organization.slug,
            &course.slug,
            &page.url_path,
        ),
        chapter: chapter.as_ref().map(|c| exercise_chapter(c, &locking)),
        model_solution_revealed,
        exercise_number: models::exercise_numbers::get_exercise_numbers(
            &mut conn,
            course.id,
            course.exercise_numbering,
        )
        .await?
        .get(exercise.id)
        .map(|n| n.number),
    }))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/me", web::get().to(get_current_user))
        .route("/courses", web::get().to(get_courses))
        .route("/courses/{id}", web::get().to(get_course))
        .route(
            "/courses/{id}/exercises",
            web::get().to(get_course_exercises),
        )
        .route("/courses/{id}/progress", web::get().to(get_course_progress))
        .route("/exams", web::get().to(get_exams))
        .route("/exams/{id}/exercises", web::get().to(get_exam_exercises))
        .route("/exercises/{id}", web::get().to(get_exercise))
        .route(
            "/exercises/{id}/answer-challenge",
            web::get().to(get_answer_challenge),
        )
        .route(
            "/exercises/{id}/files",
            web::post().to(upload_exercise_files),
        )
        .route("/exercises/{id}/submit", web::post().to(submit_exercise))
        .route(
            "/exercises/{id}/pastes",
            web::post().to(create_answer_paste),
        )
        .route(
            "/exercises/{id}/backups",
            web::post().to(create_answer_backup),
        )
        .route(
            "/exercises/{id}/submissions",
            web::get().to(get_exercise_submissions),
        )
        .route(
            "/submissions/{id}/grading",
            web::get().to(get_submission_grading),
        )
        .route(
            "/submissions/{id}/download",
            web::get().to(download_submission),
        )
        .route("/submissions/{id}/share", web::post().to(share_submission));
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod upload_tests;

/// Route-level tests: the two write routes driven through actix, so the extractors, the
/// authorization call, the multipart parsing and the error mapping are all in the picture. The
/// helper-level tests above cover the individual checks; these cover the wiring, which is where a
/// handler stops matching its own OpenAPI annotations.
///
/// Fixtures are committed, because the handlers acquire their own pool connections and cannot see
/// an open transaction. Nothing left behind is reapable (every client upload here is fresh, so it
/// is inside the retention window), which is what keeps the reaper's unfiltered tests unaffected.
#[cfg(test)]
mod route_tests;
