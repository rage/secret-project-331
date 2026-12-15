//! Route tests for pasting and sharing from the course material, and for opening, listing and
//! revoking the links, driven through actix with a signed-in session.
//!
//! Fixtures are committed, because the handlers acquire their own pool connections and cannot see
//! an open transaction.

use crate::controllers::{course_material::exercises, files, main_frontend::shared_submissions};
use crate::domain::models_requests::JwtKey;
use crate::prelude::*;
use crate::test_helper::*;
use actix_session::{SessionMiddleware, storage::CookieSessionStore};
use actix_web::cookie::{Cookie, Key, SameSite};
use actix_web::http::StatusCode;
use actix_web::{App, test};
use chrono::{Duration, Utc};
use models::exercise_slide_submission_shares::{OwnSubmissionShare, SharedSubmissionInfo};
use models::library::grading::{StudentExerciseSlideSubmission, StudentExerciseTaskSubmission};
use sqlx::Connection;
use std::sync::Arc;

const BOUNDARY: &str = "pastetestboundary";
const SESSION_KEY_BYTES: &[u8] =
    b"answer-paste-tests-cookie-signing-key-that-is-long-enough-abcdef";

/// Puts a user into the session without going through a login flow, so `AuthUser` resolves.
async fn test_login(user_id: web::Path<Uuid>, session: actix_session::Session) -> HttpResponse {
    let now = Utc::now();
    crate::domain::authentication::remember(
        &session,
        models::users::User {
            id: *user_id,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            upstream_id: None,
            email_domain: None,
        },
    )
    .expect("remember the user");
    HttpResponse::Ok().finish()
}

macro_rules! paste_app {
    () => {{
        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .expect("pool");
        let file_store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .app_data(web::Data::from(file_store))
                .app_data(web::Data::new(init_app_conf().expect("app conf")))
                .app_data(web::Data::new(JwtKey::test_key()))
                .app_data(web::Data::new(
                    crate::domain::answer_proof::test_support::proofs(true),
                ))
                .service(web::resource("/test-login/{user_id}").route(web::post().to(test_login)))
                .service(
                    web::scope("/api/v0/course-material/exercises")
                        .configure(exercises::_add_routes),
                )
                .service(web::scope("/api/v0/files").configure(files::_add_routes))
                .service(
                    web::scope("/api/v0/main-frontend/shared-submissions")
                        .configure(shared_submissions::_add_routes),
                )
                .wrap(
                    SessionMiddleware::builder(
                        CookieSessionStore::default(),
                        Key::from(SESSION_KEY_BYTES),
                    )
                    .cookie_secure(false)
                    .cookie_same_site(SameSite::Lax)
                    .cookie_path("/".to_string())
                    .build(),
                ),
        )
        .await
    }};
}

macro_rules! login {
    ($app:expr, $user:expr) => {{
        let request = test::TestRequest::post()
            .uri(&format!("/test-login/{}", $user))
            .to_request();
        let response = test::call_service(&$app, request).await;
        assert_eq!(response.status(), StatusCode::OK);
        response
            .response()
            .cookies()
            .next()
            .expect("session cookie")
            .into_owned()
    }};
}

/// A committed course exercise whose one slide has a file task and a JSON task, both of a service
/// whose info is cached so the shared view reaches no exercise service. `student` and `classmate`
/// are enrolled and have opened the exercise; `outsider` never enrolled; `teacher` teaches the
/// course.
struct Fixture {
    course: Uuid,
    exercise: Uuid,
    chapter: Uuid,
    slide: Uuid,
    file_task: Uuid,
    json_task: Uuid,
    student: Uuid,
    classmate: Uuid,
    outsider: Uuid,
    teacher: Uuid,
}

async fn insert_task(conn: &mut PgConnection, slide: Uuid, slug: &str, order_number: i32) -> Uuid {
    models::exercise_tasks::insert(
        conn,
        models::PKeyPolicy::Generate,
        models::exercise_tasks::NewExerciseTask {
            exercise_slide_id: slide,
            exercise_type: slug.to_string(),
            assignment: vec![],
            public_spec: Some(serde_json::Value::Null),
            private_spec: Some(serde_json::Value::Null),
            model_solution_spec: Some(serde_json::Value::Null),
            order_number,
        },
    )
    .await
    .expect("exercise task")
}

async fn insert_user(conn: &mut PgConnection, name: &str) -> Uuid {
    models::users::insert(
        conn,
        models::PKeyPolicy::Generate,
        &format!("{name}-{}@example.com", Uuid::new_v4()),
        None,
        None,
    )
    .await
    .expect("user")
}

async fn fixture() -> Fixture {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: student, :org, course: course, instance: instance, :course_module, chapter: chapter, :page, exercise: exercise, slide: slide);
    let slug = format!("paste-test-{}", Uuid::new_v4());
    let service = models::exercise_services::insert_exercise_service(
        tx.as_mut(),
        &models::exercise_services::ExerciseServiceNewOrUpdate {
            name: slug.clone(),
            slug: slug.clone(),
            public_url: "http://example.com/api/service".to_string(),
            internal_url: None,
            max_reprocessing_submissions_at_once: 1,
            is_global_admin_only: false,
            is_experimental: false,
        },
    )
    .await
    .expect("exercise service");
    models::exercise_service_info::insert(
        tx.as_mut(),
        &models::exercise_service_info::PathInfo {
            exercise_service_id: service.id,
            user_interface_iframe_path: "/iframe".to_string(),
            grade_endpoint_path: "/grade".to_string(),
            public_spec_endpoint_path: "/public-spec".to_string(),
            model_solution_spec_endpoint_path: "/model-solution".to_string(),
            has_custom_view: false,
            supports_native_client: false,
            produces_file_answers: true,
            declares_spec_files: false,
        },
    )
    .await
    .expect("service info");
    let file_task = insert_task(tx.as_mut(), slide, &slug, 0).await;
    let json_task = insert_task(tx.as_mut(), slide, &slug, 1).await;
    let classmate = insert_user(tx.as_mut(), "classmate").await;
    let outsider = insert_user(tx.as_mut(), "outsider").await;
    let teacher = insert_user(tx.as_mut(), "teacher").await;
    models::roles::insert(
        tx.as_mut(),
        teacher,
        models::roles::UserRole::Teacher,
        models::roles::RoleDomain::Course(course),
    )
    .await
    .expect("teacher role");
    for user in [student, classmate] {
        models::course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            models::course_instance_enrollments::NewCourseInstanceEnrollment {
                course_id: course,
                course_instance_id: instance.id,
                user_id: user,
            },
        )
        .await
        .expect("enrollment");
        models::user_exercise_states::upsert_selected_exercise_slide_id(
            tx.as_mut(),
            user,
            exercise,
            Some(course),
            None,
            Some(slide),
        )
        .await
        .expect("exercise state");
    }
    tx.commit().await;
    Fixture {
        course,
        exercise,
        chapter,
        slide,
        file_task,
        json_task,
        student,
        classmate,
        outsider,
        teacher,
    }
}

async fn connect() -> PgConnection {
    PgConnection::connect(&isolated_database_url().await)
        .await
        .expect("connection")
}

/// Gives the user full points or none on the exercise.
async fn set_passed(fixture: &Fixture, user: Uuid, passed: bool) {
    let mut conn = connect().await;
    let state = models::user_exercise_states::get_or_create_user_exercise_state(
        &mut conn,
        user,
        fixture.exercise,
        Some(fixture.course),
        None,
    )
    .await
    .expect("state");
    models::user_exercise_states::update(
        &mut conn,
        models::user_exercise_states::UserExerciseStateUpdate {
            id: state.id,
            score_given: Some(if passed { 1.0 } else { 0.0 }),
            activity_progress: state.activity_progress,
            reviewing_stage: state.reviewing_stage,
            grading_progress: state.grading_progress,
        },
    )
    .await
    .expect("score");
}

fn multipart_body(contents: &str) -> Vec<u8> {
    format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"answer.tar.zst\"\r\nContent-Type: application/octet-stream\r\n\r\n{contents}\r\n--{BOUNDARY}--\r\n",
        Uuid::new_v4()
    )
    .into_bytes()
}

/// Uploads one file the way the host uploads for its iframe, and returns the request's status and
/// the file's id.
async fn upload(
    app: &impl actix_web::dev::Service<
        actix_http::Request,
        Response = actix_web::dev::ServiceResponse,
        Error = actix_web::Error,
    >,
    cookie: &Cookie<'static>,
    task: Uuid,
    for_snapshot: bool,
) -> (StatusCode, Option<Uuid>) {
    let query = if for_snapshot { "?for=snapshot" } else { "" };
    let request = test::TestRequest::post()
        .uri(&format!("/api/v0/files/answer-uploads/{task}{query}"))
        .insert_header((
            "Content-Type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        ))
        .set_payload(multipart_body("fn main() {}"))
        .cookie(cookie.clone())
        .to_request();
    let response = test::call_service(app, request).await;
    let status = response.status();
    if status != StatusCode::OK {
        return (status, None);
    }
    let body: serde_json::Value = test::read_body_json(response).await;
    let id = body[0]["id"]
        .as_str()
        .map(|id| Uuid::parse_str(id).expect("id"));
    (status, id)
}

/// The whole slide's answer: the file task's upload and the JSON task's data.
fn slide_answer(fixture: &Fixture, file: Uuid) -> StudentExerciseSlideSubmission {
    StudentExerciseSlideSubmission {
        exercise_slide_id: fixture.slide,
        exercise_task_submissions: vec![
            StudentExerciseTaskSubmission::files(fixture.file_task, vec![file], None),
            StudentExerciseTaskSubmission::json(
                fixture.json_task,
                serde_json::json!({ "selected": "b" }),
            ),
        ],
    }
}

fn json_answer(fixture: &Fixture) -> StudentExerciseSlideSubmission {
    StudentExerciseSlideSubmission {
        exercise_slide_id: fixture.slide,
        exercise_task_submissions: vec![StudentExerciseTaskSubmission::json(
            fixture.json_task,
            serde_json::json!({ "selected": "a" }),
        )],
    }
}

fn paste_request(
    exercise: Uuid,
    cookie: &Cookie<'static>,
    body: &StudentExerciseSlideSubmission,
) -> actix_http::Request {
    test::TestRequest::post()
        .uri(&format!(
            "/api/v0/course-material/exercises/{exercise}/pastes"
        ))
        .cookie(cookie.clone())
        .set_json(body)
        .to_request()
}

fn view_request(token: Uuid, cookie: &Cookie<'static>) -> actix_http::Request {
    test::TestRequest::get()
        .uri(&format!("/api/v0/main-frontend/shared-submissions/{token}"))
        .cookie(cookie.clone())
        .to_request()
}

fn message_key(body: &serde_json::Value) -> &str {
    body["message_key"].as_str().unwrap_or_default()
}

macro_rules! paste_ok {
    ($app:expr, $fixture:expr, $cookie:expr, $body:expr) => {{
        let response =
            test::call_service(&$app, paste_request($fixture.exercise, $cookie, $body)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let link: exercises::AnswerShareLink = test::read_body_json(response).await;
        assert!(
            link.paste_url
                .ends_with(&format!("/shared-submissions/{}", link.share_id))
        );
        link
    }};
}

macro_rules! status_and_key {
    ($app:expr, $request:expr) => {{
        let response = test::call_service(&$app, $request).await;
        let status = response.status();
        let body: serde_json::Value = test::read_body_json(response).await;
        (status, message_key(&body).to_string())
    }};
}

/// Paste does not depend on the answer's shape: a file answer and a JSON answer on one slide are
/// stored together and both shown to the link's viewer.
#[actix_web::test]
async fn a_multi_task_slide_with_a_file_and_a_json_answer_is_pasted_and_shown_whole() {
    let fixture = fixture().await;
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let (_, file) = upload(&app, &cookie, fixture.file_task, false).await;
    let link = paste_ok!(
        app,
        fixture,
        &cookie,
        &slide_answer(&fixture, file.expect("file"))
    );

    let response = test::call_service(&app, view_request(link.share_id, &cookie)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let info: SharedSubmissionInfo = test::read_body_json(response).await;
    assert!(!info.is_graded);
    let shown: Vec<_> = info
        .tasks
        .iter()
        .map(|task| {
            let answer = task.previous_submission.as_ref().expect("an answer");
            (
                task.id,
                answer.answer_kind,
                answer.data_json.clone(),
                answer.data_files.as_ref().map(|files| files[0].id),
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            (
                fixture.file_task,
                models::exercise_task_submissions::AnswerKind::File,
                None,
                file
            ),
            (
                fixture.json_task,
                models::exercise_task_submissions::AnswerKind::Json,
                Some(serde_json::json!({ "selected": "b" })),
                None
            ),
        ]
    );
    assert_eq!(
        models::exercise_slide_submissions::exercise_slide_submission_count_with_exercise_and_user_ids(
            &mut connect().await,
            fixture.exercise,
            fixture.student
        )
        .await
        .expect("count"),
        0,
        "a paste is not a submission"
    );
}

#[actix_web::test]
async fn a_file_answer_can_be_uploaded_and_pasted_after_the_deadline_and_out_of_tries() {
    let fixture = fixture().await;
    let mut conn = connect().await;
    models::exercises::set_deadline(
        &mut conn,
        fixture.exercise,
        Some(Utc::now() - Duration::days(1)),
    )
    .await
    .expect("deadline");
    models::exercises::set_try_limit(&mut conn, fixture.exercise, true, Some(0))
        .await
        .expect("try limit");
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let (status, _) = upload(&app, &cookie, fixture.file_task, false).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a submission's upload is refused"
    );
    let (status, file) = upload(&app, &cookie, fixture.file_task, true).await;
    assert_eq!(status, StatusCode::OK);
    paste_ok!(
        app,
        fixture,
        &cookie,
        &slide_answer(&fixture, file.expect("file"))
    );
}

#[actix_web::test]
async fn an_exam_exercise_is_not_found() {
    let fixture = fixture().await;
    let mut conn = connect().await;
    let organization_id = models::courses::get_course(&mut conn, fixture.course)
        .await
        .expect("course")
        .organization_id;
    let exam = models::exams::insert(
        &mut conn,
        models::PKeyPolicy::Generate,
        &models::exams::NewExam {
            name: "Exam".to_string(),
            starts_at: Some(Utc::now() - Duration::hours(1)),
            ends_at: Some(Utc::now() + Duration::hours(1)),
            time_minutes: 60,
            organization_id,
            minimum_points_treshold: 0,
            grade_manually: false,
        },
    )
    .await
    .expect("exam");
    models::exercises::move_to_exam_for_tests(&mut conn, fixture.exercise, exam)
        .await
        .expect("move the exercise into the exam");
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let (status, _) = status_and_key!(
        app,
        paste_request(fixture.exercise, &cookie, &json_answer(&fixture))
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = status_and_key!(
        app,
        test::TestRequest::post()
            .uri(&format!(
                "/api/v0/course-material/exercises/{}/submissions/{}/share",
                fixture.exercise,
                Uuid::new_v4()
            ))
            .cookie(cookie.clone())
            .to_request()
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn an_exercise_in_a_closed_chapter_cannot_be_pasted() {
    let fixture = fixture().await;
    models::chapters::set_opens_at(
        &mut connect().await,
        fixture.chapter,
        Utc::now() + Duration::days(2),
    )
    .await
    .expect("opens_at");
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let (status, _) = status_and_key!(
        app,
        paste_request(fixture.exercise, &cookie, &json_answer(&fixture))
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn a_user_who_never_enrolled_cannot_paste() {
    let fixture = fixture().await;
    let app = paste_app!();
    let cookie = login!(app, fixture.outsider);
    let (status, key) = status_and_key!(
        app,
        paste_request(fixture.exercise, &cookie, &json_answer(&fixture))
    );
    assert_eq!(
        (status, key.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "not_enrolled")
    );
}

/// Submit answers the slide the student was given, so a paste does too.
#[actix_web::test]
async fn an_answer_to_another_slide_is_refused() {
    let fixture = fixture().await;
    let other_slide = models::exercise_slides::insert(
        &mut connect().await,
        models::PKeyPolicy::Generate,
        fixture.exercise,
        1,
    )
    .await
    .expect("slide");
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let mut answer = json_answer(&fixture);
    answer.exercise_slide_id = other_slide;
    let (status, key) = status_and_key!(app, paste_request(fixture.exercise, &cookie, &answer));
    assert_eq!(
        (status, key.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "wrong_exercise_slide")
    );
}

#[actix_web::test]
async fn invalid_answers_are_refused_like_a_submit() {
    let fixture = fixture().await;
    let other = fixture_with_upload_of_other_user(&fixture).await;
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    let task_answer = |answer| StudentExerciseSlideSubmission {
        exercise_slide_id: fixture.slide,
        exercise_task_submissions: answer,
    };
    let cases = [
        (
            task_answer(vec![StudentExerciseTaskSubmission::files(
                fixture.file_task,
                vec![],
                None,
            )]),
            "",
        ),
        (
            task_answer(vec![StudentExerciseTaskSubmission {
                exercise_task_id: fixture.json_task,
                answer_kind: None,
                data_json: None,
                data_files: Some(vec![Uuid::new_v4()]),
            }]),
            "",
        ),
        (
            task_answer(vec![
                StudentExerciseTaskSubmission::json(fixture.json_task, serde_json::json!(1)),
                StudentExerciseTaskSubmission::json(fixture.json_task, serde_json::json!(2)),
            ]),
            "",
        ),
        (
            task_answer(vec![StudentExerciseTaskSubmission::files(
                fixture.file_task,
                vec![other],
                None,
            )]),
            "unknown_upload",
        ),
    ];
    for (answer, expected_key) in cases {
        let (status, key) = status_and_key!(app, paste_request(fixture.exercise, &cookie, &answer));
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer:?}");
        if !expected_key.is_empty() {
            assert_eq!(key, expected_key);
        }
    }
}

/// An upload of the classmate's, bound to the same exercise.
async fn fixture_with_upload_of_other_user(fixture: &Fixture) -> Uuid {
    let mut conn = connect().await;
    let upload = models::file_uploads::insert(
        &mut conn,
        "theirs.tar.zst",
        &format!("paste-tests/{}", Uuid::new_v4()),
        "application/octet-stream",
        Some(fixture.classmate),
        None,
    )
    .await
    .expect("file upload");
    models::exercise_answer_uploads::insert_many(
        &mut conn,
        fixture.exercise,
        fixture.classmate,
        &[upload],
        models::exercise_answer_uploads::AnswerUploadOrigin::Iframe,
    )
    .await
    .expect("binding");
    upload
}

#[actix_web::test]
async fn pastes_past_the_rate_and_the_cap_are_refused_with_distinct_keys() {
    let fixture = fixture().await;
    let app = paste_app!();
    let cookie = login!(app, fixture.student);
    for _ in 0..3 {
        paste_ok!(app, fixture, &cookie, &json_answer(&fixture));
    }
    let response = test::call_service(
        &app,
        paste_request(fixture.exercise, &cookie, &json_answer(&fixture)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        response
            .headers()
            .contains_key(actix_web::http::header::RETRY_AFTER)
    );
    let body: serde_json::Value = test::read_body_json(response).await;
    assert_eq!(message_key(&body), "paste_rate_limited");

    let mut conn = connect().await;
    for paste in models::exercise_answer_snapshots::get_by_user_and_exercise(
        &mut conn,
        fixture.student,
        fixture.exercise,
    )
    .await
    .expect("pastes")
    {
        models::exercise_answer_snapshots::backdate(&mut conn, paste.id, Duration::hours(2))
            .await
            .expect("aging the paste");
    }
    insert_aged_pastes_with_links(
        &mut conn,
        &models::exercise_answer_snapshots::NewExerciseAnswerSnapshot {
            user_id: fixture.student,
            course_id: fixture.course,
            exercise_id: fixture.exercise,
            exercise_slide_id: fixture.slide,
            purpose: models::exercise_answer_snapshots::SnapshotPurpose::Paste,
        },
        usize::try_from(
            crate::domain::exercise_services::answer_snapshots::MAX_PASTES_PER_USER_AND_EXERCISE
                - 3,
        )
        .expect("cap"),
        Duration::hours(2),
    )
    .await;
    let (status, key) = status_and_key!(
        app,
        paste_request(fixture.exercise, &cookie, &json_answer(&fixture))
    );
    assert_eq!(
        (status, key.as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "paste_limit_reached")
    );

    for share in
        models::exercise_slide_submission_shares::list_by_creator(&mut conn, fixture.student)
            .await
            .expect("links")
    {
        models::exercise_slide_submission_shares::revoke(
            &mut conn,
            share.share_id,
            fixture.student,
        )
        .await
        .expect("removing the link");
    }
    paste_ok!(app, fixture, &cookie, &json_answer(&fixture));
}

#[actix_web::test]
async fn a_failing_answers_link_opens_to_the_course_and_stays_open_after_the_sharer_passes() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let link = paste_ok!(app, fixture, &student, &json_answer(&fixture));
    set_passed(&fixture, fixture.student, true).await;

    let classmate = login!(app, fixture.classmate);
    let response = test::call_service(&app, view_request(link.share_id, &classmate)).await;
    assert_eq!(response.status(), StatusCode::OK);

    models::chapters::set_opens_at(
        &mut connect().await,
        fixture.chapter,
        Utc::now() + Duration::days(2),
    )
    .await
    .expect("opens_at");
    let response = test::call_service(&app, view_request(link.share_id, &classmate)).await;
    assert_eq!(
        response.status(),
        StatusCode::FORBIDDEN,
        "the exercise's chapter must be open to the viewer"
    );
    let teacher = login!(app, fixture.teacher);
    let response = test::call_service(&app, view_request(link.share_id, &teacher)).await;
    assert_eq!(response.status(), StatusCode::OK, "staff always see it");
}

#[actix_web::test]
async fn a_passing_answers_link_opens_only_to_staff_and_students_who_passed() {
    let fixture = fixture().await;
    set_passed(&fixture, fixture.student, true).await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let link = paste_ok!(app, fixture, &student, &json_answer(&fixture));
    set_passed(&fixture, fixture.student, false).await;

    let classmate = login!(app, fixture.classmate);
    let response = test::call_service(&app, view_request(link.share_id, &classmate)).await;
    assert_eq!(
        response.status(),
        StatusCode::FORBIDDEN,
        "judged when the link was made, not when it is opened"
    );
    set_passed(&fixture, fixture.classmate, true).await;
    let response = test::call_service(&app, view_request(link.share_id, &classmate)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let teacher = login!(app, fixture.teacher);
    let response = test::call_service(&app, view_request(link.share_id, &teacher)).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[actix_web::test]
async fn a_student_lists_and_revokes_their_own_links_only() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let link = paste_ok!(app, fixture, &student, &json_answer(&fixture));
    let list = |cookie: &Cookie<'static>| {
        test::TestRequest::get()
            .uri("/api/v0/main-frontend/shared-submissions")
            .cookie(cookie.clone())
            .to_request()
    };
    let revoke = |cookie: &Cookie<'static>| {
        test::TestRequest::delete()
            .uri(&format!(
                "/api/v0/main-frontend/shared-submissions/{}",
                link.share_id
            ))
            .cookie(cookie.clone())
            .to_request()
    };
    let listed: Vec<OwnSubmissionShare> =
        test::read_body_json(test::call_service(&app, list(&student)).await).await;
    assert_eq!(
        listed
            .iter()
            .map(|s| (s.share_id, s.exercise_id, s.is_graded))
            .collect::<Vec<_>>(),
        vec![(link.share_id, fixture.exercise, false)]
    );

    let classmate = login!(app, fixture.classmate);
    let revoked: bool =
        test::read_body_json(test::call_service(&app, revoke(&classmate)).await).await;
    assert!(!revoked, "holding the token is no authority to revoke");
    let revoked: bool =
        test::read_body_json(test::call_service(&app, revoke(&student)).await).await;
    assert!(revoked);

    let response = test::call_service(&app, view_request(link.share_id, &student)).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let listed: Vec<OwnSubmissionShare> =
        test::read_body_json(test::call_service(&app, list(&student)).await).await;
    assert!(listed.is_empty());
}

#[actix_web::test]
async fn a_reset_ends_the_link_and_deletes_the_paste() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let link = paste_ok!(app, fixture, &student, &json_answer(&fixture));
    let mut conn = connect().await;
    models::exercises::reset_exercises_for_selected_users(
        &mut conn,
        &[(fixture.student, vec![fixture.exercise])],
        None,
        fixture.course,
        None,
    )
    .await
    .expect("reset");

    let response = test::call_service(&app, view_request(link.share_id, &student)).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        models::exercise_answer_snapshots::count_pastes(
            &mut conn,
            fixture.student,
            fixture.exercise
        )
        .await
        .expect("count"),
        0
    );
}

/// "Need help?" on a graded submission shares that submission instead of copying it.
#[actix_web::test]
async fn sharing_a_submission_links_to_it_and_only_the_owner_can_share_it() {
    let fixture = fixture().await;
    let mut conn = connect().await;
    let submission = models::exercise_slide_submissions::insert_exercise_slide_submission(
        &mut conn,
        models::exercise_slide_submissions::NewExerciseSlideSubmission {
            exercise_slide_id: fixture.slide,
            course_id: Some(fixture.course),
            exam_id: None,
            user_id: fixture.student,
            exercise_id: fixture.exercise,
            user_points_update_strategy:
                models::exercise_task_gradings::UserPointsUpdateStrategy::CanAddPointsButCannotRemovePoints,
        },
    )
    .await
    .expect("submission");
    let app = paste_app!();
    let share = |cookie: &Cookie<'static>| {
        test::TestRequest::post()
            .uri(&format!(
                "/api/v0/course-material/exercises/{}/submissions/{}/share",
                fixture.exercise, submission.id
            ))
            .cookie(cookie.clone())
            .to_request()
    };
    let classmate = login!(app, fixture.classmate);
    let (status, _) = status_and_key!(app, share(&classmate));
    assert_eq!(status, StatusCode::NOT_FOUND);

    let student = login!(app, fixture.student);
    let response = test::call_service(&app, share(&student)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let link: exercises::AnswerShareLink = test::read_body_json(response).await;
    let stored = models::exercise_slide_submission_shares::get_by_id(&mut conn, link.share_id)
        .await
        .expect("share");
    assert_eq!(stored.exercise_slide_submission_id, Some(submission.id));
    assert_eq!(stored.exercise_answer_snapshot_id, None);
    assert!(!stored.shared_answer_passed);
}

/// The path and query of an answer file's lasting link, as the test app routes it.
fn answer_file_request(
    download_url: &str,
    cookie: Option<&Cookie<'static>>,
) -> actix_http::Request {
    let path = &download_url[download_url
        .find("/api/v0/files/answers/")
        .expect("an answer file link")..];
    let request = test::TestRequest::get().uri(path);
    match cookie {
        Some(cookie) => request.cookie(cookie.clone()),
        None => request,
    }
    .to_request()
}

macro_rules! answer_file_status {
    ($app:expr, $url:expr, $cookie:expr) => {
        test::call_service(&$app, answer_file_request($url, $cookie))
            .await
            .status()
    };
}

#[actix_web::test]
async fn a_pasted_files_lasting_link_opens_to_its_student_staff_and_share_viewers() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, file) = upload(&app, &student, fixture.file_task, false).await;
    let file = file.expect("file");
    let link = paste_ok!(app, fixture, &student, &slide_answer(&fixture, file));

    let classmate = login!(app, fixture.classmate);
    let response = test::call_service(&app, view_request(link.share_id, &classmate)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let info: SharedSubmissionInfo = test::read_body_json(response).await;
    let shared_url = info
        .tasks
        .iter()
        .find_map(|task| task.previous_submission.as_ref()?.data_files.clone())
        .expect("the file")[0]
        .download_url
        .clone();
    assert!(shared_url.ends_with(&format!(
        "/api/v0/files/answers/{file}?share={}",
        link.share_id
    )));
    let plain_url = models::exercise_task_submissions::answer_file_download_url("", file);

    let teacher = login!(app, fixture.teacher);
    assert_eq!(
        answer_file_status!(app, &plain_url, Some(&student)),
        StatusCode::FOUND
    );
    assert_eq!(
        answer_file_status!(app, &plain_url, Some(&teacher)),
        StatusCode::FOUND
    );
    assert_eq!(
        answer_file_status!(app, &shared_url, Some(&classmate)),
        StatusCode::FOUND
    );
    assert_eq!(
        answer_file_status!(app, &plain_url, Some(&classmate)),
        StatusCode::FORBIDDEN,
        "without the share, a classmate is a stranger"
    );
    assert_eq!(
        answer_file_status!(app, &shared_url, None),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        answer_file_status!(
            app,
            &format!("{plain_url}?share={}", Uuid::new_v4()),
            Some(&classmate)
        ),
        StatusCode::NOT_FOUND
    );

    let response = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!(
                "/api/v0/main-frontend/shared-submissions/{}",
                link.share_id
            ))
            .cookie(student.clone())
            .to_request(),
    )
    .await;
    assert!(response.status().is_success());
    assert_eq!(
        answer_file_status!(app, &shared_url, Some(&classmate)),
        StatusCode::NOT_FOUND,
        "a revoked share opens nothing"
    );
}

/// A share opens the files of the answer it shows and no other.
#[actix_web::test]
async fn a_share_does_not_open_another_answers_file() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, shared_file) = upload(&app, &student, fixture.file_task, false).await;
    let link = paste_ok!(
        app,
        fixture,
        &student,
        &slide_answer(&fixture, shared_file.expect("file"))
    );
    let (_, other_file) = upload(&app, &student, fixture.file_task, false).await;
    paste_ok!(
        app,
        fixture,
        &student,
        &slide_answer(&fixture, other_file.expect("file"))
    );

    let classmate = login!(app, fixture.classmate);
    let other_url = format!(
        "{}?share={}",
        models::exercise_task_submissions::answer_file_download_url("", other_file.expect("file")),
        link.share_id
    );
    assert_eq!(
        answer_file_status!(app, &other_url, Some(&classmate)),
        StatusCode::NOT_FOUND
    );
}

/// Graded submissions are found through their task submission, not a snapshot.
#[actix_web::test]
async fn a_submitted_files_lasting_link_opens_to_its_student_and_staff_only() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, file) = upload(&app, &student, fixture.file_task, false).await;
    let file = file.expect("file");
    let mut conn = connect().await;
    let submission = models::exercise_slide_submissions::insert_exercise_slide_submission(
        &mut conn,
        models::exercise_slide_submissions::NewExerciseSlideSubmission {
            exercise_slide_id: fixture.slide,
            course_id: Some(fixture.course),
            exam_id: None,
            user_id: fixture.student,
            exercise_id: fixture.exercise,
            user_points_update_strategy:
                models::exercise_task_gradings::UserPointsUpdateStrategy::CanAddPointsButCannotRemovePoints,
        },
    )
    .await
    .expect("submission");
    models::exercise_task_submissions::insert(
        &mut conn,
        PKeyPolicy::Generate,
        submission.id,
        fixture.slide,
        fixture.file_task,
        &models::library::grading::SubmittedAnswer::File {
            file_upload_ids: vec![file],
            metadata: None,
        },
    )
    .await
    .expect("task submission");
    let url = models::exercise_task_submissions::answer_file_download_url("", file);

    let teacher = login!(app, fixture.teacher);
    let classmate = login!(app, fixture.classmate);
    assert_eq!(
        answer_file_status!(app, &url, Some(&student)),
        StatusCode::FOUND
    );
    assert_eq!(
        answer_file_status!(app, &url, Some(&teacher)),
        StatusCode::FOUND
    );
    assert_eq!(
        answer_file_status!(app, &url, Some(&classmate)),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        answer_file_status!(
            app,
            &models::exercise_task_submissions::answer_file_download_url("", Uuid::new_v4()),
            Some(&teacher)
        ),
        StatusCode::NOT_FOUND
    );
}

/// Points the fixture's exercise service at `service_url` and has it offer repacking there.
async fn offer_repacking(fixture: &Fixture, service_url: &str) {
    let mut conn = connect().await;
    let task = models::exercise_tasks::get_exercise_task_by_id(&mut conn, fixture.file_task)
        .await
        .expect("task");
    let service = models::exercise_services::get_exercise_service_by_exercise_type(
        &mut conn,
        &task.exercise_type,
    )
    .await
    .expect("service");
    sqlx::query("UPDATE exercise_services SET internal_url = $1 WHERE id = $2")
        .bind(service_url)
        .bind(service.id)
        .execute(&mut conn)
        .await
        .expect("internal url");
    let info = models::exercise_service_info::get_service_info(&mut conn, service.id)
        .await
        .expect("service info");
    models::exercise_service_info::upsert_service_info(
        &mut conn,
        service.id,
        &models::exercise_service_info::ExerciseServiceInfoApi {
            service_name: service.name,
            user_interface_iframe_path: info.user_interface_iframe_path,
            grade_endpoint_path: info.grade_endpoint_path,
            public_spec_endpoint_path: info.public_spec_endpoint_path,
            model_solution_spec_endpoint_path: info.model_solution_spec_endpoint_path,
            has_custom_view: Some(info.has_custom_view),
            csv_export_definitions_endpoint_path: None,
            csv_export_answers_endpoint_path: None,
            supports_native_client: info.supports_native_client,
            produces_file_answers: info.produces_file_answers,
            declares_spec_files: info.declares_spec_files,
            repository_preparation_endpoint_path: None,
            private_spec_schema_endpoint_path: None,
            answer_archive_endpoint_path: Some("/answer-archive".to_string()),
            submission_cost: None,
            prepares_answers: false,
        },
    )
    .await
    .expect("offer repacking");
}

/// A pasted file's lasting link, plain and with the share.
async fn pasted_file_links(
    app: &impl actix_web::dev::Service<
        actix_http::Request,
        Response = actix_web::dev::ServiceResponse,
        Error = actix_web::Error,
    >,
    fixture: &Fixture,
    student: &Cookie<'static>,
) -> (Uuid, String, String) {
    let (_, file) = upload(app, student, fixture.file_task, false).await;
    let file = file.expect("file");
    let response = test::call_service(
        app,
        paste_request(fixture.exercise, student, &slide_answer(fixture, file)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let link: exercises::AnswerShareLink = test::read_body_json(response).await;
    let plain_url = models::exercise_task_submissions::answer_file_download_url("", file);
    let shared_url = format!("{plain_url}?share={}", link.share_id);
    (file, plain_url, shared_url)
}

#[actix_web::test]
async fn a_repacked_download_streams_what_the_exercise_service_makes() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let classmate = login!(app, fixture.classmate);
    let (file, plain_url, shared_url) = pasted_file_links(&app, &fixture, &student).await;
    let mut service = mockito::Server::new_async().await;
    offer_repacking(&fixture, &service.url()).await;
    let repack = service
        .mock("POST", "/answer-archive")
        .match_body(mockito::Matcher::AllOf(vec![
            mockito::Matcher::PartialJson(serde_json::json!({
                "answer": { "name": "answer.tar.zst" },
                "public_spec": null,
                "format": "zip",
                "include_template": true,
            })),
            mockito::Matcher::Regex(format!("/api/v0/files/claimed/{file}\\?download-claim=")),
        ]))
        .with_header("content-type", "application/zip")
        .with_body("repacked")
        .expect(2)
        .create_async()
        .await;

    let response = test::call_service(
        &app,
        answer_file_request(
            &format!("{plain_url}?format=zip&include_template=1"),
            Some(&student),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let disposition = response
        .headers()
        .get("content-disposition")
        .expect("an attachment")
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(disposition.contains("answer.zip"), "{disposition}");
    assert_eq!(
        response.headers().get("cache-control").expect("no caching"),
        "no-store"
    );
    assert_eq!(test::read_body(response).await, "repacked");

    let response = test::call_service(
        &app,
        answer_file_request(
            &format!("{shared_url}&format=zip&include_template=true"),
            Some(&classmate),
        ),
    )
    .await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "a share viewer may repack"
    );
    assert_eq!(
        answer_file_status!(
            app,
            &format!("{plain_url}?format=zip&include_template=1"),
            Some(&classmate)
        ),
        StatusCode::FORBIDDEN,
        "a stranger is refused before the service is asked"
    );
    assert_eq!(
        answer_file_status!(app, &format!("{plain_url}?format=zip"), None),
        StatusCode::UNAUTHORIZED
    );
    repack.assert_async().await;
}

#[actix_web::test]
async fn the_stored_form_redirects_without_asking_the_service() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, plain_url, _) = pasted_file_links(&app, &fixture, &student).await;
    let mut service = mockito::Server::new_async().await;
    offer_repacking(&fixture, &service.url()).await;
    let repack = service
        .mock("POST", "/answer-archive")
        .expect(0)
        .create_async()
        .await;

    for query in [
        "format=tar.zst",
        "include_template=0",
        "format=tar.zst&include_template=false",
    ] {
        assert_eq!(
            answer_file_status!(app, &format!("{plain_url}?{query}"), Some(&student)),
            StatusCode::FOUND,
            "{query}"
        );
    }
    assert_eq!(
        answer_file_status!(app, &format!("{plain_url}?format=rar"), Some(&student)),
        StatusCode::BAD_REQUEST
    );
    repack.assert_async().await;
}

#[actix_web::test]
async fn a_service_that_does_not_repack_answers_404() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, plain_url, _) = pasted_file_links(&app, &fixture, &student).await;

    assert_eq!(
        answer_file_status!(app, &format!("{plain_url}?format=zip"), Some(&student)),
        StatusCode::NOT_FOUND
    );
}

#[actix_web::test]
async fn a_service_refusing_the_answer_is_unprocessable() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, plain_url, _) = pasted_file_links(&app, &fixture, &student).await;
    let mut service = mockito::Server::new_async().await;
    offer_repacking(&fixture, &service.url()).await;
    service
        .mock("POST", "/answer-archive")
        .with_status(400)
        .with_body(r#"{"message":"The answer archive could not be repacked"}"#)
        .create_async()
        .await;

    assert_eq!(
        answer_file_status!(app, &format!("{plain_url}?format=zip"), Some(&student)),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[actix_web::test]
async fn repacked_downloads_are_rate_limited_per_user() {
    let fixture = fixture().await;
    let app = paste_app!();
    let student = login!(app, fixture.student);
    let (_, plain_url, _) = pasted_file_links(&app, &fixture, &student).await;
    let mut service = mockito::Server::new_async().await;
    offer_repacking(&fixture, &service.url()).await;
    service
        .mock("POST", "/answer-archive")
        .with_body("repacked")
        .expect(10)
        .create_async()
        .await;
    let url = format!("{plain_url}?format=zip");

    for _ in 0..10 {
        assert_eq!(
            answer_file_status!(app, &url, Some(&student)),
            StatusCode::OK
        );
    }
    assert_eq!(
        answer_file_status!(app, &url, Some(&student)),
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        answer_file_status!(app, &plain_url, Some(&student)),
        StatusCode::FOUND,
        "the stored file stays downloadable"
    );
}
