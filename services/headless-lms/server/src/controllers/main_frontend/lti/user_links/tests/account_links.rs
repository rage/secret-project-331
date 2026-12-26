//! Finding and removing account links.

use headless_lms_lti::tool::linking;
use models::lti::lti_launches::LtiLaunchFilters;
use models::roles::{RoleDomain, UserRole};
use sqlx::Connection;

use super::*;

async fn make_admin(user_id: Uuid) {
    let conn = &mut connection().await;
    models::roles::insert(conn, user_id, UserRole::Admin, RoleDomain::Global)
        .await
        .unwrap();
}

/// The details of the launch log's rows about the user, oldest first.
async fn log_of(user_id: Uuid) -> Vec<String> {
    let filters = LtiLaunchFilters {
        user_id: Some(user_id),
        ..Default::default()
    };
    let page = lti_launches::get_page(&mut connection().await, &filters, 100, 0).await;
    let rows = page.unwrap().into_iter().rev();
    rows.map(|row| row.error_detail.unwrap_or_default())
        .collect()
}

async fn get(browser: &Browser, path: &str) -> Answer {
    let request = TestRequest::get().uri(&format!("{API}{path}"));
    browser.send(request).await
}

async fn delete(browser: &Browser, path: &str) -> StatusCode {
    let request = TestRequest::delete().uri(&format!("{API}{path}"));
    browser.send(request).await.status
}

#[actix_web::test]
async fn a_learner_removes_only_their_own_link() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let link = fixture.link("7", learner).await;
    let own = format!("/{link}");
    let stranger = app.browser(fixture.other).await;
    assert_eq!(get(&stranger, "").await.json::<Value>(), json!([]));
    assert_eq!(delete(&stranger, &own).await, StatusCode::NOT_FOUND);
    assert!(fixture.linked_sub(learner).await.is_some());

    let browser = app.browser(learner).await;
    let listed: Value = get(&browser, "").await.json();
    assert_eq!(listed[0]["id"], json!(link));
    assert_eq!(listed[0]["platform_name"], json!("Test platform"));
    assert_eq!(listed[0]["is_locked"], json!(false));
    assert!(listed[0].get("sub").is_none());
    assert_eq!(delete(&browser, &own).await, StatusCode::OK);
    assert_eq!(fixture.linked_sub(learner).await, None);
    let removed = format!("account link {link} removed by its owner");
    assert_eq!(log_of(learner).await, [removed]);
    assert_eq!(delete(&browser, &own).await, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn only_a_global_admin_reaches_the_links_of_others() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, admin) = (fixture.learner, fixture.other);
    let link = fixture.link("7", learner).await;
    let links = format!("/users/{learner}");
    let theirs = format!("{links}/{link}");
    let search = format!("/search?registration_id={}&sub=7", fixture.registration_id);
    // Not even one's own through the admin endpoints.
    for user in [admin, learner] {
        let browser = app.browser(user).await;
        for path in [&links, &search] {
            assert_eq!(get(&browser, path).await.status, StatusCode::FORBIDDEN);
        }
        assert_eq!(delete(&browser, &theirs).await, StatusCode::FORBIDDEN);
    }
    assert!(fixture.linked_sub(learner).await.is_some());

    make_admin(admin).await;
    let browser = app.browser(admin).await;
    for path in [&links, &search] {
        let listed: Value = get(&browser, path).await.json();
        assert_eq!(listed[0]["sub"], json!("7"));
    }
    let wrong_user = format!("/users/{admin}/{link}");
    assert_eq!(delete(&browser, &wrong_user).await, StatusCode::NOT_FOUND);
    assert_eq!(delete(&browser, &theirs).await, StatusCode::OK);
    assert_eq!(fixture.linked_sub(learner).await, None);
    let removed = format!("account link {link} removed by admin {admin}");
    assert_eq!(log_of(learner).await, [removed]);
}

#[actix_web::test]
async fn an_admin_removes_their_own_link_only_as_its_owner() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let admin = fixture.other;
    make_admin(admin).await;
    let browser = app.browser(admin).await;
    let link = fixture.link("7", admin).await;
    let own = format!("/users/{admin}/{link}");
    assert_eq!(delete(&browser, &own).await, StatusCode::OK);
    let removed = format!("account link {link} removed by its owner");
    assert_eq!(log_of(admin).await, [removed]);

    // Refused after an exam, unlike the removal of another's link.
    let link = fixture.link("7", admin).await;
    models::exams::enroll(&mut connection().await, fixture.exam_id, admin, false)
        .await
        .unwrap();
    let own = format!("/users/{admin}/{link}");
    assert_eq!(
        delete(&browser, &own).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert!(fixture.linked_sub(admin).await.is_some());
}

#[actix_web::test]
async fn a_link_that_opened_an_exam_is_removed_only_by_an_admin() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, other) = (fixture.learner, fixture.other);
    let link = fixture.link("7", learner).await;
    let browser = app.browser(learner).await;
    let launch = Waiting::start(&app, &fixture.launch).await;
    assert_eq!(launch.open(&browser).await, opened(&fixture.path));
    assert!(!fixture.is_enrolled(learner).await);

    let listed: Value = get(&browser, "").await.json();
    assert_eq!(listed[0]["is_locked"], json!(true));
    let refused = delete(&browser, &format!("/{link}")).await;
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fixture.linked_sub(learner).await.as_deref(), Some("7"));

    let mut conn = connection().await;
    let mut tx = conn.begin().await.unwrap();
    linking::unlink(&mut tx, link, learner, other)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // The exam stays open to the account that launched it.
    assert!(fixture.is_eligible(learner).await);
    let launch = Waiting::start(&app, &fixture.launch).await;
    let step = launch.confirm(&app.browser(other).await, other).await;
    assert_eq!(step, opened(&fixture.path));
}

#[actix_web::test]
async fn a_link_is_not_removed_while_a_launch_opens_an_exam() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let link = fixture.link("7", learner).await;
    let browser = app.browser(learner).await;

    let mut conn = connection().await;
    let mut tx = conn.begin().await.unwrap();
    let mut launch = fixture.launch.clone();
    launch.launch_id = LaunchLog::new(LtiRole::Tool)
        .record_accepted(&mut tx)
        .await
        .unwrap();
    linking::open(&mut tx, &launch, learner, false)
        .await
        .unwrap();
    let path = format!("/{link}");
    let (status, ()) = tokio::join!(delete(&browser, &path), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        tx.commit().await.unwrap();
    });
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(fixture.linked_sub(learner).await.is_some());
}

#[actix_web::test]
async fn a_deleted_account_that_opened_an_exam_is_not_replaced_until_an_admin_removes_its_link() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, admin) = (fixture.learner, fixture.other);
    let launch = Waiting::start(&app, &fixture.launch).await;
    launch.confirm(&app.browser(learner).await, learner).await;
    let learners_email = email_of(learner).await;
    let mut conn = connection().await;
    let links = lti_user_links::get_by_user_with_platform(&mut conn, learner)
        .await
        .unwrap();
    assert_eq!(links[0].account_email.as_ref(), Some(&learners_email));
    models::users::delete_user(&mut conn, learner)
        .await
        .unwrap();
    make_admin(admin).await;

    let browser = app.browser(admin).await;
    let launch = Waiting::start(&app, &fixture.launch).await;
    let step = launch.confirm(&browser, admin).await;
    assert_eq!(step["conflict"], "platform_user_linked", "{step}");
    let shown = step.to_string();
    assert!(!shown.contains(&learners_email) && !shown.contains(&learner.to_string()));

    let search = format!("/search?registration_id={}&sub=7", fixture.registration_id);
    let found: Value = get(&browser, &search).await.json();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["user_id"], json!(learner));
    assert_eq!(found[0]["is_account_deleted"], json!(true));
    assert_eq!(found[0]["account_email"], Value::Null);
    let link = found[0]["id"].as_str().unwrap();
    let theirs = format!("/users/{learner}/{link}");
    assert_eq!(delete(&browser, &theirs).await, StatusCode::OK);
    assert_eq!(get(&browser, &search).await.json::<Value>(), json!([]));
    let step = launch.confirm(&browser, admin).await;
    assert_eq!(step, opened(&fixture.path));
}
