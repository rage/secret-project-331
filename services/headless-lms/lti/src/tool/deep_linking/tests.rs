//! The code tests need `REDIS_URL` and fail without it.

use headless_lms_base::config::LtiConfiguration;
use headless_lms_models::PKeyPolicy;
use headless_lms_models::lti::lti_platform_registrations::{self, NewLtiPlatformRegistration};
use headless_lms_models::lti::{LtiRegistrationState, LtiRole};
use headless_lms_models::test_helper::*;
use headless_lms_utils::cache::Cache;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::{Value, json};

use super::*;
use crate::CourseContent;
use crate::audit::LaunchLog;
use crate::protocol::claims::ClaimedIdentity;
use crate::state::LaunchContent;

const ISSUER: &str = "https://moodle.example.com";
const RETURN_URL: &str = "https://moodle.example.com/mod/lti/contentitem_return.php?id=1&sesskey=x";
const DATA: &str = r#"opaque "data" + ä"#;

fn settings() -> DeepLinkingSettings {
    DeepLinkingSettings {
        deep_link_return_url: RETURN_URL.to_string(),
        accept_types: vec![LTI_RESOURCE_LINK.to_string()],
        accept_presentation_document_targets: vec!["iframe".to_string(), "window".to_string()],
        accept_multiple: Some(true),
        accept_lineitem: None,
        data: Some(DATA.into()),
    }
}

async fn connected_store() -> LtiStateStore {
    let url = std::env::var("REDIS_URL").expect("the deep linking tests need REDIS_URL");
    let cache = Cache::new(&url).unwrap();
    for _ in 0..50 {
        if cache.initial_connection_successful() {
            return LtiStateStore::new(cache);
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("REDIS_URL is set but Redis cannot be reached");
}

/// An accepted request of the platform's user 42.
struct Request {
    registration: LtiPlatformRegistration,
    launch: PendingLaunch,
    platform_deployment_id: String,
}

async fn request(conn: &mut PgConnection) -> Request {
    let draft = insert_lti_platform_registration(conn).await;
    let registration = update(conn, &draft, |new| {
        // Unique, because (issuer, client id) is.
        new.issuer = Some(ISSUER.to_string());
        new.auth_login_url = Some(format!("{ISSUER}/mod/lti/auth.php"));
    })
    .await;
    let platform_deployment_id = Uuid::new_v4().to_string();
    let deployment = lti_platform_deployments::insert(
        conn,
        PKeyPolicy::Generate,
        registration.id,
        &platform_deployment_id,
        None,
    )
    .await
    .unwrap();
    let launch_id = LaunchLog::new(LtiRole::Tool)
        .record_accepted(conn)
        .await
        .unwrap();
    Request {
        launch: PendingLaunch {
            launch_id,
            registration_id: registration.id,
            deployment_id: deployment.id,
            sub: "42".try_into().ok(),
            content: LaunchContent::Pick(settings()),
            roles: vec![],
            platform_name: registration.name.clone(),
            identity: ClaimedIdentity {
                name: Some("Ada Lovelace".into()),
                ..Default::default()
            },
            locale: None,
            from_frame: true,
        },
        registration,
        platform_deployment_id,
    }
}

async fn update(
    conn: &mut PgConnection,
    old: &LtiPlatformRegistration,
    change: impl FnOnce(&mut NewLtiPlatformRegistration),
) -> LtiPlatformRegistration {
    edit_lti_platform_registration(conn, old.id, change).await
}

fn picking(request: &Request, user_id: Uuid) -> Picking {
    Picking {
        launch_id: request.launch.launch_id,
        user_id,
        sub: "42".try_into().unwrap(),
        registration_id: request.registration.id,
        deployment_id: request.launch.deployment_id,
        settings: settings(),
        from_frame: true,
    }
}

fn submission(picking: Picking, items: Vec<PickedItem>) -> Submission {
    Submission { picking, items }
}

fn exam_item(score_maximum: Option<f64>) -> PickedItem {
    PickedItem {
        target: LtiTarget::Exam(Uuid::nil()),
        title: "Tentti <1>".to_string(),
        score_maximum,
    }
}

fn code_in(path: &str) -> &str {
    path.strip_prefix("/lti/deep-link?code=").unwrap()
}

fn rejection<T: std::fmt::Debug>(result: LtiResult<T>) -> LtiErrorCode {
    result.unwrap_err().rejection().unwrap()
}

fn verified_claims(signer: &LtiSigner, issuer: &str, jwt: &str) -> Value {
    let keys = signer.public_keys();
    let kid = jsonwebtoken::decode_header(jwt).unwrap().kid.unwrap();
    let key = DecodingKey::from_jwk(keys.find(&kid).unwrap()).unwrap();
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[issuer]);
    jsonwebtoken::decode::<Value>(jwt, &key, &validation)
        .unwrap()
        .claims
}

#[tokio::test]
async fn the_response_is_signed_for_the_platform_and_echoes_the_request() {
    insert_data!(:tx, :user);
    let request = request(tx.as_mut()).await;
    let registration_id = request.registration.id;
    lti_user_links::insert(tx.as_mut(), registration_id, &"42".into(), user)
        .await
        .unwrap();
    let signer = LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap();
    let submission = submission(picking(&request, user), vec![exam_item(Some(12.0))]);
    let response = sign_response(tx.as_mut(), &signer, &submission)
        .await
        .unwrap();
    assert_eq!(response.return_url.as_str(), RETURN_URL);

    let claims = verified_claims(&signer, ISSUER, response.jwt.expose_secret());
    let (issued, expires) = (claims["iat"].as_i64(), claims["exp"].as_i64());
    assert_eq!(expires.unwrap() - issued.unwrap(), 305);
    assert!(claims["nonce"].as_str().unwrap().len() >= 32);
    // The whole payload, so that nothing about the teacher can be in it.
    assert_eq!(
        claims,
        json!({
            "iss": request.registration.client_id,
            "aud": ISSUER,
            "iat": issued,
            "exp": expires,
            "nonce": claims["nonce"],
            "https://purl.imsglobal.org/spec/lti/claim/message_type": "LtiDeepLinkingResponse",
            "https://purl.imsglobal.org/spec/lti/claim/version": "1.3.0",
            "https://purl.imsglobal.org/spec/lti/claim/deployment_id":
                request.platform_deployment_id,
            "https://purl.imsglobal.org/spec/lti-dl/claim/data": DATA,
            "https://purl.imsglobal.org/spec/lti-dl/claim/content_items": [{
                "type": "ltiResourceLink",
                "title": "Tentti <1>",
                "custom": { "target": format!("exam:{}", Uuid::nil()) },
                "window": { "targetName": "_blank" },
                "lineItem": { "scoreMaximum": 12.0 },
            }],
        })
    );

    let other = sign_response(tx.as_mut(), &signer, &submission)
        .await
        .unwrap();
    let other = verified_claims(&signer, ISSUER, other.jwt.expose_secret());
    assert_ne!(other["nonce"], claims["nonce"]);
}

#[test]
fn an_item_only_has_what_the_platform_accepts() {
    let mut settings = settings();
    let item = |settings: &DeepLinkingSettings, score| {
        let picked = PickedItem {
            target: LtiTarget::Content(CourseContent::Course {
                language_group: Uuid::nil(),
            }),
            ..exam_item(score)
        };
        serde_json::to_value(content_item(settings, &picked)).unwrap()
    };
    assert_eq!(item(&settings, None).get("lineItem"), None);
    assert_eq!(
        item(&settings, Some(5.0))["lineItem"],
        json!({ "scoreMaximum": 5.0 })
    );
    settings.accept_lineitem = Some(false);
    settings.accept_presentation_document_targets = vec!["iframe".to_string()];
    let item = item(&settings, Some(5.0));
    assert_eq!(item.get("lineItem"), None);
    assert_eq!(item.get("window"), None);
    assert_eq!(item.get("url"), None);
}

#[test]
fn a_big_item_fits_the_platforms_limits() {
    let picked = PickedItem {
        title: "t".repeat(300),
        ..exam_item(Some(340.0))
    };
    let item = serde_json::to_value(content_item(&settings(), &picked)).unwrap();
    assert_eq!(item["lineItem"]["scoreMaximum"], json!(100.0));
    assert_eq!(item["title"], json!("t".repeat(255)));
}

#[tokio::test]
async fn the_return_url_must_be_on_the_platform() {
    insert_data!(:tx);
    let registration = request(tx.as_mut()).await.registration;
    let registration = update(tx.as_mut(), &registration, |new| {
        new.auth_login_url = Some("https://login.example.com:8443/auth".to_string());
    })
    .await;
    let check = |url: &str| {
        let settings = DeepLinkingSettings {
            deep_link_return_url: url.to_string(),
            ..settings()
        };
        check_request(&registration, &settings).map_err(|error| error.rejection().unwrap())
    };
    for url in [RETURN_URL, "https://login.example.com:8443/return"] {
        assert_eq!(check(url), Ok(()), "{url}");
    }
    for url in [
        "https://evil.example.com/return",
        "http://moodle.example.com/return",
        "https://moodle.example.com:444/return",
        "https://moodle.example.com.evil.example.com/return",
        "https://moodle.example.com@evil.example.com/return",
        "https://user@moodle.example.com/return",
        "https://user:pw@moodle.example.com/return",
        "https://sub.moodle.example.com/return",
        "https://login.example.com/return",
        "javascript:alert(1)//moodle.example.com",
        "data:text/html,x",
        "/return",
        "",
    ] {
        assert_eq!(check(url), Err(LtiErrorCode::InvalidClaims), "{url}");
    }

    let only_files = DeepLinkingSettings {
        accept_types: vec!["file".to_string()],
        ..settings()
    };
    assert!(check_request(&registration, &only_files).is_err());
}

#[tokio::test]
async fn an_issuer_that_is_not_a_web_address_allows_nothing() {
    insert_data!(:tx);
    let registration = request(tx.as_mut()).await.registration;
    let registration = update(tx.as_mut(), &registration, |new| {
        new.issuer = Some("urn:platform".to_string());
        new.auth_login_url = Some("data:text/html,x".to_string());
    })
    .await;
    for url in ["urn:platform", "data:text/html,x", RETURN_URL] {
        let settings = DeepLinkingSettings {
            deep_link_return_url: url.to_string(),
            ..settings()
        };
        assert!(return_url(&registration, &settings).is_err(), "{url}");
    }
}

#[tokio::test]
async fn the_picker_keeps_what_the_launch_asked_for() {
    let store = connected_store().await;
    insert_data!(:tx, :user);
    let request = request(tx.as_mut()).await;
    let path = start_picking(&store, &request.launch, &settings(), user)
        .await
        .unwrap();
    let opened = take_picking(&store, &code_in(path.expose_secret()).into(), user)
        .await
        .unwrap();
    let expected = picking(&request, user);
    assert_eq!(
        serde_json::to_value(opened).unwrap(),
        serde_json::to_value(expected).unwrap()
    );

    let anonymous = PendingLaunch {
        sub: None,
        ..request.launch
    };
    let anonymous = start_picking(&store, &anonymous, &settings(), user).await;
    assert_eq!(rejection(anonymous), LtiErrorCode::InvalidClaims);
}

#[tokio::test]
async fn a_code_works_once_for_its_own_account_and_purpose() {
    let store = connected_store().await;
    insert_data!(:tx, :user);
    let request = request(tx.as_mut()).await;
    let picking = picking(&request, user);

    let code = store.put(&picking).await.unwrap();
    assert_eq!(
        rejection(take_picking(&store, &code, Uuid::new_v4()).await),
        LtiErrorCode::LaunchExpired
    );
    let code = store.put(&picking).await.unwrap();
    assert_eq!(
        rejection(take_submission(&store, &code).await),
        LtiErrorCode::LaunchExpired
    );

    let items = vec![exam_item(None)];
    let chosen = submission(picking.clone(), items);
    let code = store.put(&chosen).await.unwrap();
    let taken = take_submission(&store, &code).await.unwrap();
    assert_eq!(
        serde_json::to_value(taken).unwrap(),
        serde_json::to_value(chosen).unwrap()
    );
    assert_eq!(
        rejection(take_submission(&store, &code).await),
        LtiErrorCode::LaunchExpired
    );
    let code = store.put(&submission(picking, vec![])).await.unwrap();
    assert_eq!(
        rejection(take_picking(&store, &code, user).await),
        LtiErrorCode::LaunchExpired
    );
}

#[tokio::test]
async fn nothing_is_signed_after_the_platform_or_the_link_is_gone() {
    insert_data!(:tx, :user);
    let request = request(tx.as_mut()).await;
    let signer = LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap();
    let submission = submission(picking(&request, user), vec![]);

    let unlinked = sign_response(tx.as_mut(), &signer, &submission).await;
    assert_eq!(rejection(unlinked), LtiErrorCode::AccountConflict);

    lti_user_links::insert(tx.as_mut(), request.registration.id, &"42".into(), user)
        .await
        .unwrap();
    let moved = update(tx.as_mut(), &request.registration, |new| {
        new.issuer = Some("https://elsewhere.example.com".to_string());
        new.auth_login_url = Some("https://elsewhere.example.com/auth".to_string());
    })
    .await;
    let elsewhere = sign_response(tx.as_mut(), &signer, &submission).await;
    assert_eq!(rejection(elsewhere), LtiErrorCode::InvalidClaims);

    lti_platform_registrations::set_state(tx.as_mut(), moved.id, LtiRegistrationState::Inactive)
        .await
        .unwrap();
    let inactive = sign_response(tx.as_mut(), &signer, &submission).await;
    assert_eq!(rejection(inactive), LtiErrorCode::RegistrationInactive);
}
