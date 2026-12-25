//! Runs a pass of the score syncer on demand, because a test cannot wait out the program's interval.
//!
//! Registers `/syncer/...`.

use headless_lms_lti::delivery::syncer::{self, ScoreSyncer, SyncSummary};
use headless_lms_lti::keys::LtiSigner;
use headless_lms_utils::cache::Cache;

use crate::prelude::*;

#[derive(Debug, Deserialize)]
struct TickQuery {
    /// Only this `lti_platform_registrations` row's scores. All platforms when absent.
    registration_id: Option<Uuid>,
}

/**
POST `/api/v0/mock-lti-platform/syncer/tick?registration_id=:id` - Sends the scores that are due and
answers how many were sent, failed, given up and only looked at.

The `lti-syncer` program may have sent a score first, so tests must poll what the platform received.
*/
async fn tick(
    pool: web::Data<PgPool>,
    cache: web::Data<Cache>,
    signer: web::Data<LtiSigner>,
    app_conf: web::Data<ApplicationConfiguration>,
    query: web::Query<TickQuery>,
) -> ControllerResult<web::Json<SyncSummary>> {
    let token = skip_authorize();
    let syncer = ScoreSyncer::new(
        pool.as_ref().clone(),
        cache.as_ref().clone(),
        signer.into_inner(),
        &app_conf.lti_configuration,
    )
    .with_first_pause(syncer::first_pause(app_conf.test_mode));
    let summary = syncer.run_once(query.registration_id).await?;
    token.authorized_ok(web::Json(summary))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/syncer/tick", web::post().to(tick));
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use actix_web::{App, HttpServer, test};
    use headless_lms_lti::protocol::ags::{
        ActivityProgress, GradingProgress as AgsGradingProgress, SCOPE_LINE_ITEM_READONLY, Score,
    };
    use headless_lms_lti::protocol::claims::ResourceLinkClaim;
    use headless_lms_lti::score_sources::{LearnerScore, Points, ScoreOutcome, ScoreSource};
    use headless_lms_lti::{CourseContent, LtiResult, LtiTarget};
    use models::course_instance_enrollments::NewCourseInstanceEnrollment;
    use models::exercises::GradingProgress;
    use models::library::user_exercise_state_updater::update_user_exercise_state;
    use models::lti::exam_scores::test_exam::TestExam;
    use models::lti::lti_course_publications::{self, LtiReportMode};
    use models::lti::lti_platform_registrations;
    use models::lti::lti_platform_resource_links::{self, NewLtiPlatformResourceLink};
    use models::lti::lti_score_changes::{self, ScoreChangeKind};
    use models::lti::lti_scores::{self, LtiScoreOverview, LtiScoreStatus};
    use models::lti::scored_content::ScoredContent;
    use models::lti::{lti_exam_publications, lti_platform_link_users, lti_user_links};
    use models::teacher_grading_decisions::TeacherDecisionType;
    use models::{user_exercise_slide_states, user_exercise_states};

    use super::super::state::{Service, ServiceFault, state};
    use super::super::{_add_routes as add_mock_routes, ags, mock_url};
    use super::*;
    use crate::programs::seed::seed_lti::grades::{
        MOCK_PLATFORM_DEPLOYMENT_ROW_ID, MOCK_PLATFORM_REGISTRATION_ID, seed_mock_platform,
    };
    use crate::test_helper::*;

    /// Never connects, so that no pause or token of the seeded registration reaches the shared Redis.
    fn cache_without_redis() -> Cache {
        Cache::new("redis://127.0.0.1:1").unwrap()
    }

    #[actix_web::test]
    async fn a_tick_answers_with_what_it_did() {
        let app_conf = init_app_conf().unwrap();
        let signer = LtiSigner::from_config(&app_conf.lti_configuration).unwrap();
        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .app_data(web::Data::new(cache_without_redis()))
                .app_data(web::Data::new(signer))
                .app_data(web::Data::new(app_conf))
                .configure(add_mock_routes),
        )
        .await;
        let uri = format!("/syncer/tick?registration_id={}", Uuid::new_v4());
        let request = test::TestRequest::post().uri(&uri).to_request();
        let summary: SyncSummary = test::call_and_read_body_json(&app, request).await;
        assert_eq!(summary, SyncSummary::default());
    }

    /// One point more each time it is asked.
    #[derive(Default)]
    struct GrowingScore(AtomicU32);

    #[async_trait::async_trait]
    impl ScoreSource for GrowingScore {
        async fn score(
            &self,
            _conn: &mut PgConnection,
            _target: &LtiTarget,
            _report_mode: LtiReportMode,
            _user_id: Uuid,
        ) -> LtiResult<ScoreOutcome> {
            Ok(ScoreOutcome::Send(LearnerScore {
                points: Some(Points {
                    given: f64::from(self.0.fetch_add(1, Ordering::SeqCst)),
                    maximum: 100.0,
                }),
                activity_progress: ActivityProgress::Completed,
                grading_progress: AgsGradingProgress::FullyGraded,
            }))
        }
    }

    /// The mock's routes on a real port, because the syncer makes real requests.
    fn serve_mock(app_conf: &mut ApplicationConfiguration) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        app_conf.base_url = format!("http://{}", listener.local_addr().unwrap());
        let app_conf = web::Data::new(app_conf.clone());
        let signer = web::Data::new(LtiSigner::from_config(&app_conf.lti_configuration).unwrap());
        let server = HttpServer::new(move || {
            App::new()
                .app_data(app_conf.clone())
                .app_data(signer.clone())
                .service(web::scope("/api/v0/mock-lti-platform").configure(add_mock_routes))
        })
        .workers(1)
        .disable_signals()
        .listen(listener)
        .unwrap()
        .run();
        actix_web::rt::spawn(server);
    }

    fn set_score_fault(session: &str, status: u16) {
        let fault = ServiceFault {
            status: Some(status),
            times: Some(1),
            ..Default::default()
        };
        state()
            .session(session)
            .faults
            .insert(Service::Scores, fault);
    }

    /// The status of each score POST the mock got, and the user of the last.
    fn received(session: &str) -> (Vec<u16>, serde_json::Value) {
        let mut state = state();
        let scores = &state.session(session).score_requests;
        (
            scores.iter().map(|score| score.status).collect(),
            scores.last().unwrap().score["userId"].clone(),
        )
    }

    async fn send_again(pool: &PgPool, link: Uuid, user: Uuid) {
        let mut tx = pool.begin().await.unwrap();
        lti_platform_resource_links::send_scores_again(&mut tx, link, Some(user))
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    async fn seen(pool: &PgPool, exam: Uuid) -> LtiScoreOverview {
        let mut conn = pool.acquire().await.unwrap();
        let mut scores = lti_scores::get_by_exam(&mut conn, exam).await.unwrap();
        assert_eq!(scores.len(), 1);
        scores.remove(0)
    }

    /// The tests share the seeded registration, and a pass serves all of its scores.
    static SEEDED_REGISTRATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Seeds the mock platform if it is not there and points its token endpoint at this test's server.
    async fn seed(conn: &mut PgConnection, app_conf: &ApplicationConfiguration) {
        let id = MOCK_PLATFORM_REGISTRATION_ID;
        if lti_platform_registrations::get_by_id(conn, id)
            .await
            .is_err()
        {
            seed_mock_platform(conn, app_conf).await.unwrap();
        }
        let seeded = lti_platform_registrations::get_by_id(conn, id)
            .await
            .unwrap();
        let token_url = mock_url(app_conf, "token");
        lti_platform_registrations::set_site_for_testing(
            conn,
            id,
            &token_url,
            &seeded.extra_origins,
        )
        .await
        .unwrap();
    }

    /// A link of the seeded platform that the linked learner has opened. `session` names the link and
    /// the learner's `sub`, so that every test has its own.
    async fn open_link(
        conn: &mut PgConnection,
        app_conf: &ApplicationConfiguration,
        session: &str,
        user: Uuid,
        target: LtiTarget,
    ) -> Uuid {
        let link_claim = ResourceLinkClaim {
            id: session.try_into().unwrap(),
            title: None,
            description: None,
        };
        let line_item =
            ags::line_item_of_link(app_conf, session, state().session(session), &link_claim);
        let link = lti_platform_resource_links::store_launched(
            conn,
            NewLtiPlatformResourceLink {
                lti_platform_deployment_id: MOCK_PLATFORM_DEPLOYMENT_ROW_ID,
                resource_link_id: session,
                target,
                title: None,
                context_id: None,
                context_title: None,
                line_item_url: Some(&line_item),
                line_items_url: None,
                ags_scopes: &[SCOPE_LINE_ITEM_READONLY.to_string()],
            },
        )
        .await
        .unwrap()
        .id;
        lti_user_links::insert(conn, MOCK_PLATFORM_REGISTRATION_ID, &session.into(), user)
            .await
            .unwrap();
        lti_platform_link_users::record(conn, link, user, target, true)
            .await
            .unwrap();
        link
    }

    #[actix_web::test]
    async fn scores_reach_the_mock_platform() {
        let _guard = SEEDED_REGISTRATION.lock().await;
        let mut app_conf = init_app_conf().unwrap();
        serve_mock(&mut app_conf);
        let session = Uuid::new_v4().to_string();
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org);
        seed(tx.as_mut(), &app_conf).await;
        let exam = models::test_helper::insert_lti_test_exam(tx.as_mut(), org).await;
        lti_exam_publications::upsert(tx.as_mut(), exam, MOCK_PLATFORM_REGISTRATION_ID, true)
            .await
            .unwrap();
        let target = LtiTarget::Exam(exam);
        let link = open_link(tx.as_mut(), &app_conf, &session, user, target).await;
        // Finding the column in the first pass would look at the score twice.
        let named = lti_platform_resource_links::get_by_id(tx.as_mut(), link)
            .await
            .unwrap()
            .named_line_item_url
            .unwrap();
        lti_platform_resource_links::confirm_line_item(tx.as_mut(), link, &named)
            .await
            .unwrap();
        tx.commit().await;

        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let signer = LtiSigner::from_config(&app_conf.lti_configuration).unwrap();
        let syncer = ScoreSyncer::new(
            pool.clone(),
            cache_without_redis(),
            Arc::new(signer),
            &app_conf.lti_configuration,
        )
        .with_source(Arc::new(GrowingScore::default()));
        let resend_and_sync = async || {
            send_again(&pool, link, user).await;
            sync(&syncer).await
        };

        // Two changes within a second. The mock refuses the second one if it is sent in the same.
        for _ in 0..2 {
            assert_eq!(resend_and_sync().await.sent, 1);
        }
        {
            let mut state = state();
            let sent: Vec<Score> = state
                .session(&session)
                .score_requests
                .iter()
                .map(|request| serde_json::from_value(request.score.clone()).unwrap())
                .collect();
            assert_eq!(sent.len(), 2);
            assert!(sent[0].score_given < sent[1].score_given);
            assert!(sent[1].timestamp - sent[0].timestamp >= chrono::Duration::seconds(1));
            assert!(sent[1].timestamp <= Utc::now());
        }
        set_score_fault(&session, 503);
        assert_eq!(resend_and_sync().await.failed, 1);
        set_score_fault(&session, 422);
        assert_eq!(resend_and_sync().await.failed, 1);
        let refused = seen(&pool, exam).await;
        assert_eq!(refused.status, LtiScoreStatus::Failing);
        assert_eq!(
            refused.last_error.as_deref(),
            Some("The platform answered 422")
        );
        assert_eq!(resend_and_sync().await.sent, 1);

        let (statuses, sub) = received(&session);
        assert_eq!(statuses, [204, 204, 503, 422, 204]);
        assert_eq!(sub, session);
    }

    #[actix_web::test]
    async fn course_points_reach_the_mock_platform() {
        let _guard = SEEDED_REGISTRATION.lock().await;
        let mut app_conf = init_app_conf().unwrap();
        serve_mock(&mut app_conf);
        let session = Uuid::new_v4().to_string();
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org, :course, instance: instance, :course_module, chapter: _chapter, :page, :exercise, :slide, task: _task);
        seed(tx.as_mut(), &app_conf).await;
        models::exercises::edit_for_testing(tx.as_mut(), exercise, |it| it.score_maximum = 10)
            .await
            .unwrap();
        models::course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        let language_group = models::courses::get_course_language_group_id(tx.as_mut(), course)
            .await
            .unwrap();
        lti_course_publications::upsert(
            tx.as_mut(),
            language_group,
            MOCK_PLATFORM_REGISTRATION_ID,
            true,
            LtiReportMode::Points,
        )
        .await
        .unwrap();

        // Answered before the link is first opened.
        user_exercise_states::upsert_selected_exercise_slide_id(
            tx.as_mut(),
            user,
            exercise,
            Some(course),
            None,
            Some(slide),
        )
        .await
        .unwrap();
        let exercise_state = user_exercise_states::get_or_create_user_exercise_state(
            tx.as_mut(),
            user,
            exercise,
            Some(course),
            None,
        )
        .await
        .unwrap()
        .id;
        let slide_state = user_exercise_slide_states::get_or_insert_by_unique_index(
            tx.as_mut(),
            exercise_state,
            slide,
        )
        .await
        .unwrap()
        .id;
        user_exercise_slide_states::update(
            tx.as_mut(),
            slide_state,
            Some(6.5),
            GradingProgress::FullyGraded,
        )
        .await
        .unwrap();
        update_user_exercise_state(tx.as_mut(), exercise_state)
            .await
            .unwrap();
        let target = LtiTarget::Content(CourseContent::Course { language_group });
        let link = open_link(tx.as_mut(), &app_conf, &session, user, target).await;
        let changed = ScoreChangeKind::Changed;
        lti_score_changes::link_changed(tx.as_mut(), link, Some(user), changed)
            .await
            .unwrap();
        tx.commit().await;

        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let syncer = ScoreSyncer::new(
            pool.clone(),
            cache_without_redis(),
            Arc::new(LtiSigner::from_config(&app_conf.lti_configuration).unwrap()),
            &app_conf.lti_configuration,
        );
        assert_eq!(sync(&syncer).await.sent, 1);

        let mut conn = pool.acquire().await.unwrap();
        for points in [3.0, 9.0] {
            models::teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
                &mut conn,
                exercise_state,
                exercise,
                TeacherDecisionType::CustomPoints,
                points,
                None,
                None,
                false,
            )
            .await
            .unwrap();
            user_exercise_states::recalculate_by_id_and_exercise_id(
                &mut conn,
                exercise_state,
                exercise,
            )
            .await
            .unwrap();
            assert_eq!(sync(&syncer).await.sent, 1);
        }

        // What a reset does.
        user_exercise_states::delete_for_testing(&mut conn, exercise_state)
            .await
            .unwrap();
        lti_score_changes::exercises_changed(&mut conn, user, &[exercise], ScoreChangeKind::Reset)
            .await
            .unwrap();
        assert_eq!(sync(&syncer).await.sent, 1);

        let mut state = state();
        let received: Vec<_> = state
            .session(&session)
            .score_requests
            .iter()
            .map(|request| {
                let score: Score = serde_json::from_value(request.score.clone()).unwrap();
                (request.status, score.score_given, score.score_maximum)
            })
            .collect();
        assert_eq!(
            received,
            [
                (204, Some(6.5), Some(10.0)),
                (204, Some(3.0), Some(10.0)),
                (204, Some(9.0), Some(10.0)),
                (204, None, None),
            ]
        );
    }

    async fn sync(syncer: &ScoreSyncer) -> SyncSummary {
        syncer
            .run_once(Some(MOCK_PLATFORM_REGISTRATION_ID))
            .await
            .unwrap()
    }

    #[actix_web::test]
    async fn exam_points_reach_the_mock_platform_when_they_may() {
        let mut app_conf = init_app_conf().unwrap();
        serve_mock(&mut app_conf);
        let session = Uuid::new_v4().to_string();
        let link_claim = ResourceLinkClaim {
            id: "link".try_into().unwrap(),
            title: None,
            description: None,
        };
        let line_item =
            ags::line_item_of_link(&app_conf, &session, state().session(&session), &link_claim);

        // Of its own, because the mock platform's registration can only be inserted once.
        let database_url = models::test_helper::recreate_isolated_database("lti_exam_scores").await;
        let pool = PgPool::connect(&database_url).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        insert_data!(tx: tx; :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
        seed_mock_platform(&mut tx, &app_conf).await.unwrap();
        let exam = TestExam::insert(&mut tx, org, course, page, chapter).await;
        exam.grade_manually(&mut tx, true).await;
        exam.set_end(&mut tx, Some(Utc::now() + chrono::Duration::hours(1)))
            .await;
        let target = LtiTarget::Exam(exam.id);
        lti_exam_publications::upsert(&mut tx, exam.id, MOCK_PLATFORM_REGISTRATION_ID, false)
            .await
            .unwrap();
        let link = lti_platform_resource_links::store_launched(
            &mut tx,
            NewLtiPlatformResourceLink {
                lti_platform_deployment_id: MOCK_PLATFORM_DEPLOYMENT_ROW_ID,
                resource_link_id: "link",
                target,
                title: None,
                context_id: None,
                context_title: None,
                line_item_url: Some(&line_item),
                line_items_url: None,
                ags_scopes: &[SCOPE_LINE_ITEM_READONLY.to_string()],
            },
        )
        .await
        .unwrap()
        .id;
        lti_user_links::insert(
            &mut tx,
            MOCK_PLATFORM_REGISTRATION_ID,
            &"learner".into(),
            user,
        )
        .await
        .unwrap();
        lti_platform_link_users::record(&mut tx, link, user, target, true)
            .await
            .unwrap();
        exam.answer(&mut tx, user, 0, Some(4.0), GradingProgress::FullyGraded)
            .await;
        tx.commit().await.unwrap();

        let signer = LtiSigner::from_config(&app_conf.lti_configuration).unwrap();
        let syncer = ScoreSyncer::new(
            pool.clone(),
            cache_without_redis(),
            Arc::new(signer),
            &app_conf.lti_configuration,
        );
        let mut conn = pool.acquire().await.unwrap();
        let scores = || -> Vec<serde_json::Value> {
            let mut state = state();
            let requests = &state.session(&session).score_requests;
            requests
                .iter()
                .map(|request| request.score.clone())
                .collect()
        };

        let changed = ScoreChangeKind::Changed;
        let content = ScoredContent::Exam(exam.id);
        send_again(&pool, link, user).await;
        assert_eq!(sync(&syncer).await.rested, 1);
        assert_eq!(seen(&pool, exam.id).await.status, LtiScoreStatus::Nothing);
        lti_exam_publications::upsert(&mut conn, exam.id, MOCK_PLATFORM_REGISTRATION_ID, true)
            .await
            .unwrap();
        lti_score_changes::content_changed(&mut conn, content, None, changed)
            .await
            .unwrap();
        assert_eq!(sync(&syncer).await.rested, 1);
        assert_eq!(seen(&pool, exam.id).await.status, LtiScoreStatus::Waiting);

        let ended_at = Utc::now() - models::exams::FINAL_AFTER_END;
        exam.set_end(&mut conn, Some(ended_at)).await;
        lti_score_changes::content_changed(&mut conn, content, None, changed)
            .await
            .unwrap();
        assert_eq!(sync(&syncer).await.rested, 1);
        let decision = exam.decide(&mut conn, user, 0, 2.5, true).await;
        assert_eq!(sync(&syncer).await.sent, 0);
        assert_eq!(scores(), Vec::<serde_json::Value>::new());

        models::teacher_grading_decisions::update_teacher_grading_decision_hidden_field(
            &mut conn,
            decision.id,
            false,
        )
        .await
        .unwrap();
        assert_eq!(sync(&syncer).await.sent, 1);
        models::exams::reset_progress_by_exam_id_and_user_id(&mut conn, exam.id, user)
            .await
            .unwrap();
        assert_eq!(sync(&syncer).await.sent, 1);
        let received = scores();
        assert_eq!(received.len(), 2);
        assert_eq!(received[0]["userId"], "learner");
        assert_eq!(received[0]["scoreGiven"], 2.5);
        assert_eq!(received[0]["scoreMaximum"], 10.0);
        assert!(received[1].get("scoreGiven").is_none());
        assert_eq!(received[1]["activityProgress"], "Initialized");
    }
}
