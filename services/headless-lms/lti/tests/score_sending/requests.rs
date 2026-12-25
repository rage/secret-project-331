//! What is requested from a platform, with which token, and what the log keeps of it.

use std::num::NonZeroU32;
use std::sync::Arc;

use async_trait::async_trait;
use headless_lms_lti::delivery::connection_check::{LtiConnectionCheckOutcome, check_connection};
use headless_lms_lti::delivery::token_client::NOT_ON_PLATFORM;
use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
use headless_lms_lti::protocol::claims::ClientAssertionClaims;
use headless_lms_lti::score_sources::{ScoreOutcome, ScoreSource};
use headless_lms_lti::{LtiResult, LtiTarget};
use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::lti::lti_service_calls::LtiPlatformService;
use headless_lms_models::lti::{lti_delivery_pauses, lti_platform_registrations};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use mockito::{Matcher, Mock, ServerGuard};
use serde_json::json;

use super::*;

/// The exam has ended, and the learner's score is due.
async fn with_due_exam_score() -> (World, Uuid) {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.25).await;
    world.end_exam().await;
    (world, learners[0])
}

async fn last_error(world: &World, user: Uuid) -> Option<String> {
    last_failure(world, user).await.0
}

/// The error, and what the platform answered to the score.
async fn last_failure(world: &World, user: Uuid) -> (Option<String>, Option<i32>) {
    let rows =
        headless_lms_models::lti::lti_scores::get_by_exam(&mut *world.conn().await, world.exam.id)
            .await
            .unwrap();
    let row = rows.into_iter().find(|row| row.user_id == user).unwrap();
    (row.last_error, row.last_http_status)
}

/// A server that must get no request at all.
async fn silent_server() -> (ServerGuard, Vec<Mock>) {
    let mut server = mockito::Server::new_async().await;
    let mut mocks = Vec::new();
    for method in ["GET", "POST"] {
        let mock = server.mock(method, Matcher::Any).expect(0);
        mocks.push(mock.create_async().await);
    }
    (server, mocks)
}

#[tokio::test]
async fn every_request_is_logged_without_secrets_or_points() {
    let (world, learner) = with_due_exam_score().await;
    let before = Utc::now().timestamp();
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.25)]);

    // One token to read the column with and one to send with.
    let requests = world.token_requests();
    assert_eq!(requests.len(), 2);
    let keys = world.signer().public_keys();
    let mut assertions = Vec::new();
    for (request, scope) in requests.iter().zip([SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE]) {
        let form: std::collections::HashMap<_, _> =
            url::form_urlencoded::parse(request).into_owned().collect();
        assert_eq!(form["grant_type"], "client_credentials");
        assert_eq!(form["scope"], scope);
        let assertion = &form["client_assertion"];
        let kid = decode_header(assertion).unwrap().kid.unwrap();
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[format!("{}/token", world.url())]);
        let key = DecodingKey::from_jwk(keys.find(&kid).unwrap()).unwrap();
        let claims = decode::<ClientAssertionClaims>(assertion, &key, &validation)
            .unwrap()
            .claims;
        assert_eq!(claims.jwt.iss, claims.sub);
        // Dated a minute back and valid for five minutes from now.
        let signed_at = claims.jwt.iat + 60;
        assert!((before..=Utc::now().timestamp()).contains(&signed_at));
        assert_eq!(claims.jwt.exp, signed_at + 300);
        assertions.push(assertion.clone());
    }

    let calls = world.calls().await;
    let base = world.url();
    let requested: Vec<_> = calls
        .iter()
        .map(|call| (call.service, call.url.as_str(), call.http_status))
        .collect();
    let [token, column] = [format!("{base}/token"), format!("{base}/columns/1")];
    let scores = format!("{column}/scores");
    let expected = [
        (LtiPlatformService::Token, token.as_str()),
        (LtiPlatformService::LineItems, column.as_str()),
        (LtiPlatformService::Token, token.as_str()),
        (LtiPlatformService::Scores, scores.as_str()),
    ]
    .map(|(service, url)| (service, url, Some(200)));
    assert_eq!(requested, expected);
    assert_eq!(calls[3].user_id, Some(learner));
    let logged = format!("{calls:?}");
    for secret in [&assertions[0], &assertions[1], &sub_of(learner)] {
        assert!(!logged.contains(secret));
    }
    for secret in ["secret-token", "3.25"] {
        assert!(!logged.contains(secret), "{secret}");
    }
}

#[tokio::test]
async fn a_url_is_requested_in_full_but_logged_without_query_and_user_info() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    let token_url = world.url().replace("http://", "http://user:password@");
    world
        .set_token_url(&format!("{token_url}/token?cursor=user-1"), &[])
        .await;
    let url = format!("{}?type_id=user-2", world.column_url(1));
    world.launch_naming(&link, Some(&url)).await;
    world.give(learners[0], 0, 4.0).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(4.0)]);
    let calls = world.calls().await;
    assert_eq!(calls.len(), 4);
    for call in calls {
        assert!(!call.url.contains(['?', '@']), "{}", call.url);
    }
}

#[tokio::test]
async fn syncers_share_a_token_until_the_platform_refuses_it() {
    let world = World::new().await;
    let link = world.course_link(1);
    world.use_link(&link).await;
    let (learners, _) = world.learners_of(&link, 1).await;
    let asked = world.token_requests().len();
    world.give(learners[0], 0, 1.0).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(1.0)]);
    assert_eq!(world.token_requests().len(), asked);

    world.renew_token("another");
    world.give(learners[0], 0, 2.0).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(2.0)]);
    assert_eq!(world.token_requests().len(), asked + 1);
}

#[tokio::test]
async fn a_refused_new_token_is_not_asked_for_again() {
    let (world, learner) = with_due_exam_score().await;
    world.answer(1, Answer::Refuses(401));
    world.sync().await;
    assert_eq!(world.token_requests().len(), 2);
    assert_eq!(world.take_received().len(), 1);
    let error = last_error(&world, learner).await;
    assert_eq!(error.as_deref(), Some("The platform answered 401"));
}

#[tokio::test]
async fn token_errors_keep_the_code_but_no_free_text() {
    let (world, learner) = with_due_exam_score().await;
    world.sync().await;
    // The token in the cache is refused too.
    world.renew_token("another");
    for (points, body, expected) in [
        (
            1.0,
            json!({ "error": "invalid_client", "error_description": "secret" }),
            "The token endpoint answered 400 (invalid_client)",
        ),
        (
            2.0,
            json!({ "error": "a secret" }),
            "The token endpoint answered 400",
        ),
    ] {
        world.refuse_tokens(Some((400, body)));
        world.give_in_exam(learner, 0, points).await;
        world.sync_after(LONG).await;
        // The answer is not about the score.
        let failure = (Some(expected.to_string()), None);
        assert_eq!(last_failure(&world, learner).await, failure);
    }
}

#[tokio::test]
async fn an_answer_without_a_readable_token_is_logged_as_a_failure() {
    let (world, learner) = with_due_exam_score().await;
    world.sync().await;
    world.take_received();
    world.renew_token("another");
    world.refuse_tokens(Some((200, json!({ "token": "secret-token" }))));
    world.give_in_exam(learner, 0, 1.0).await;
    world.sync_after(LONG).await;
    let expected = "The token endpoint's answer is not a token response";
    assert_eq!(last_error(&world, learner).await.as_deref(), Some(expected));
    let call = world.calls().await.pop().unwrap();
    assert_eq!((call.succeeded, call.http_status), (false, Some(200)));
    assert_eq!(call.error_message.as_deref(), Some(expected));

    // The lifetime of a token may come as text.
    let token = json!({ "access_token": "another", "expires_in": "3600" });
    world.refuse_tokens(Some((200, token)));
    world.sync_after(LONG).await;
    assert_eq!(world.take_points(), [Some(1.0)]);
}

#[tokio::test]
async fn an_unreachable_or_private_platform_is_logged_as_that() {
    let (mut world, learner) = with_due_exam_score().await;
    world.sync().await;
    world.take_received();
    let hidden = "The platform's address cannot be contacted";
    let https = world.url().replace("http:", "https:");
    for (points, allow_local_targets, url, expected) in [
        // Neither says which rule the address broke.
        (1.0, false, https.as_str(), hidden),
        (2.0, false, "https://10.1.2.3", hidden),
        (
            4.0,
            true,
            "http://127.0.0.1:1",
            "Connecting to the platform failed",
        ),
    ] {
        world.config.allow_local_targets = allow_local_targets;
        world.set_site(url, &[]).await;
        world
            .edit_links(|it| it.line_item_url = Some(format!("{url}/x")))
            .await;
        world.give_in_exam(learner, 0, points).await;
        world.sync_after(LONG).await;
        assert_eq!(last_error(&world, learner).await.as_deref(), Some(expected));
        let call = world.calls().await.pop().unwrap();
        assert_eq!((call.succeeded, call.http_status), (false, None));
        assert_eq!(call.error_message.as_deref(), Some(expected), "{url}");
    }
    assert_eq!(world.take_received(), []);
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let (world, learner) = with_due_exam_score().await;
    let (other, silent) = silent_server().await;
    world.redirect_to(&format!("{}/x", other.url()));
    world.sync().await;
    let error = last_error(&world, learner).await;
    assert_eq!(error.as_deref(), Some("The platform answered 307"));
    for mock in silent {
        mock.assert_async().await;
    }
}

/// The site can change after the column was found to be the link's.
#[tokio::test]
async fn an_address_is_checked_against_the_platforms_site_before_every_score() {
    let (world, learner) = with_due_exam_score().await;
    world.sync().await;
    assert_eq!(world.take_received().len(), 1);
    let calls = world.calls().await.len();
    world.set_site("http://127.0.0.1:1", &[]).await;
    world.give_in_exam(learner, 0, 4.0).await;
    world.sync().await;
    let error = last_error(&world, learner).await;
    assert_eq!(error.as_deref(), Some(NOT_ON_PLATFORM));
    assert_eq!(world.calls().await.len(), calls);

    let mut elsewhere = mockito::Server::new_async().await;
    let token = json!({ "access_token": "secret-token", "expires_in": 3600 });
    elsewhere
        .mock("POST", "/token")
        .with_body(token.to_string())
        .create_async()
        .await;
    world.set_site(&elsewhere.url(), &[world.url()]).await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_points(), [Some(4.0)]);
}

/// Panics for one learner.
struct PanickingSource(Uuid);

#[async_trait]
impl ScoreSource for PanickingSource {
    async fn score(
        &self,
        _conn: &mut PgConnection,
        _target: &LtiTarget,
        _report_mode: LtiReportMode,
        user_id: Uuid,
    ) -> LtiResult<ScoreOutcome> {
        assert_ne!(user_id, self.0, "a test panics");
        Ok(ScoreOutcome::Hold { until: None })
    }
}

#[tokio::test]
async fn a_panic_fails_only_one_score() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 3).await;
    let source = Arc::new(PanickingSource(learners[1]));
    let syncer = world.syncer().with_source(source);
    let summary = syncer.run_once(Some(world.registration)).await.unwrap();
    assert_eq!((summary.failed, summary.rested), (1, 2));
    assert_eq!(world.seen(learners[1]).await, Some(Seen::Retrying));
    let error = last_error(&world, learners[1]).await;
    assert_eq!(error.as_deref(), Some("An internal error"));
}

#[tokio::test]
async fn reaching_the_limit_between_token_and_score_is_no_failure() {
    let mut world = World::new().await;
    world.config.syncer_requests_per_minute = NonZeroU32::new(3).unwrap();
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    // A token, the column and another token.
    world.sync().await;
    assert_eq!(world.calls().await.len(), 3);
    assert_eq!(world.take_received(), []);
    assert_eq!(world.seen(learners[0]).await, Some(Seen::Waiting));
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn a_passed_connection_check_ends_a_pause() {
    use LtiConnectionCheckOutcome::{NotOffered, Refused, Works};
    let (world, _) = with_due_exam_score().await;
    let id = world.registration;
    let mut conn = world.conn().await;
    for (reading_fails_with, scope, outcome, is_ended) in [
        (Some(403), SCOPE_LINE_ITEM_READONLY, Refused, false),
        // Nothing reads the column then, so there is nothing to try.
        (None, SCOPE_SCORE, NotOffered, true),
        (None, SCOPE_LINE_ITEM_READONLY, Works, true),
    ] {
        world.fail_reading_columns(reading_fails_with);
        world
            .edit_links(|it| it.ags_scopes = vec![scope.to_string()])
            .await;
        let until = Utc::now() + Duration::minutes(5);
        lti_delivery_pauses::pause(&mut conn, id, None, until)
            .await
            .unwrap();
        let registration = lti_platform_registrations::get_by_id(&mut conn, id)
            .await
            .unwrap();
        let check = check_connection(&world.pool, world.client(), &registration)
            .await
            .unwrap();
        assert!(check.is_complete);
        let outcomes = [check.token, check.line_items].map(|it| it.outcome);
        assert_eq!(outcomes, [Works, outcome]);
        let pause = lti_delivery_pauses::get_platform_pause(&mut conn, id).await;
        assert_eq!(pause.unwrap().is_none(), is_ended);
    }
}

#[tokio::test]
async fn a_connection_check_asks_nothing_off_the_platforms_site() {
    let (world, _) = with_due_exam_score().await;
    let (other, silent) = silent_server().await;
    let url = other.url();
    world
        .edit_links(|it| it.line_items_url = Some(format!("{url}/lineitems")))
        .await;
    let registration =
        lti_platform_registrations::get_by_id(&mut *world.conn().await, world.registration)
            .await
            .unwrap();
    let check = check_connection(&world.pool, world.client(), &registration)
        .await
        .unwrap();
    assert_eq!(check.token.outcome, LtiConnectionCheckOutcome::Works);
    let line_items = check.line_items;
    assert_eq!(line_items.outcome, LtiConnectionCheckOutcome::NotCaptured);
    assert_eq!(line_items.error_message.as_deref(), Some(NOT_ON_PLATFORM));
    for mock in silent {
        mock.assert_async().await;
    }
}
