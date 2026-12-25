//! Which browser and account may open a launch, and what the others see.

use headless_lms_lti::tool::deep_linking;
use models::test_helper::take_lti_score_changes;

use super::*;

#[actix_web::test]
async fn an_unlinked_launch_stores_nothing_until_confirmed() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let browser = app.browser(learner).await;
    let launch = Waiting::start(&app, &fixture.launch).await;

    // The page may be reloaded while it asks.
    for _ in 0..2 {
        let step = launch.open(&browser).await;
        let asked = json!({
            "status": "confirm_link",
            "user_id": learner,
            "parties": {
                "platform_name": PLATFORM,
                "platform_user_name": "Maija Mallikas",
                "platform_user_email": null,
                "account_email": email_of(learner).await,
            },
        });
        assert_eq!(step, asked);
        assert_eq!(fixture.linked_sub(learner).await, None);
        assert!(!fixture.is_eligible(learner).await);
        assert_eq!(logged(launch.launch_id).await.user_id, None);
    }

    let step = launch.confirm(&browser, learner).await;
    assert_eq!(step, opened(&fixture.path));
    assert_eq!(fixture.linked_sub(learner).await.as_deref(), Some("7"));
    assert!(fixture.is_eligible(learner).await);
    assert!(!fixture.is_enrolled(learner).await);
    assert_eq!(logged(launch.launch_id).await.user_id, Some(learner));
    let noted = take_lti_score_changes(&mut connection().await, learner).await;
    assert_eq!(noted.len(), 1);

    // Even with the cookie the browser has been told to drop.
    let spent = launch.confirm(&browser, learner).await;
    assert_refused(&spent, LtiErrorCode::LaunchExpired);
    let row = reference(&spent).await;
    assert_eq!(row.error_code.as_deref(), Some("launch_expired"));
    assert_eq!(row.user_id, Some(learner));
}

#[actix_web::test]
async fn a_linked_launch_opens_at_once_also_after_a_login() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    fixture.link("7", learner).await;
    let launch = Waiting::start(&app, &fixture.launch).await;
    let signed_out = launch.send(&app.guest(), "", json!({})).await;
    assert_eq!(signed_out.status, StatusCode::UNAUTHORIZED);

    let step = launch.open(&app.browser(learner).await).await;
    assert_eq!(step, opened(&fixture.path));
    assert!(fixture.is_eligible(learner).await);
    assert!(!fixture.is_enrolled(learner).await);
}

#[actix_web::test]
async fn a_conflict_in_either_direction_is_refused_and_logged() {
    let app = TestApp::new().await;
    for (linked_sub, is_learners, expected) in [
        ("7", false, "platform_user_linked"),
        ("8", true, "account_linked"),
    ] {
        let fixture = Fixture::insert().await;
        let (learner, other) = (fixture.learner, fixture.other);
        let owner = if is_learners { learner } else { other };
        fixture.link(linked_sub, owner).await;
        let browser = app.browser(learner).await;
        let launch = Waiting::start(&app, &fixture.launch).await;

        // Confirming does not get past it either.
        for is_confirming in [false, true] {
            let step = if is_confirming {
                launch.confirm(&browser, learner).await
            } else {
                launch.open(&browser).await
            };
            assert_eq!(step["status"], "account_conflict", "{step}");
            assert_eq!(step["conflict"], expected);
            assert_eq!(step["parties"]["account_email"], email_of(learner).await);
            assert!(!step.to_string().contains(&email_of(other).await));
            let row = reference(&step).await;
            assert_eq!(row.error_code.as_deref(), Some("account_conflict"));
            assert_eq!(row.user_id, Some(learner));
        }
        assert!(!fixture.is_eligible(learner).await);
        assert_eq!(fixture.linked_sub(owner).await.as_deref(), Some(linked_sub));

        // The account the platform's user is linked to can go on with the same launch.
        if owner == other {
            let step = launch.open(&app.browser(other).await).await;
            assert_eq!(step, opened(&fixture.path));
        }
    }
}

/// With a cookie made from the code too, as whoever knows the code and how cookies are named could.
#[actix_web::test]
async fn a_wrong_browser_never_finds_a_launch() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, other) = (fixture.learner, fixture.other);
    let course = CourseLaunch::insert_public(&fixture).await;
    let launch = Waiting::start(&app, &course.launch).await;
    let own = Waiting::start(&app, &course.launch).await;
    let thief = app.browser(other).await;
    let guest = app.guest();

    let code = launch.code.as_str();
    let name = launch_cookie_name(&code.into());
    let digest = stable_digest(&[code.as_bytes()]);
    let own_secret = own.cookie.as_ref().unwrap().value();
    let nothing = serde_json::to_value(LtiSignUpPrefill::default()).unwrap();
    for forged in [
        None,
        Some(""),
        Some(code),
        Some(&name),
        Some(&digest),
        Some(own_secret),
    ] {
        let stolen = launch.with_cookie(forged);
        assert_refused(&stolen.open(&thief).await, LtiErrorCode::LaunchExpired);
        let step = stolen.confirm(&thief, other).await;
        assert_refused(&step, LtiErrorCode::LaunchExpired);
        assert_eq!(stolen.look(&guest).await, sign_in_only());
        assert_eq!(stolen.prefill(&guest).await, nothing);
    }
    assert_eq!(fixture.linked_sub(other).await, None);

    // None of that spent it.
    let step = launch.confirm(&app.browser(learner).await, learner).await;
    assert_eq!(step, opened(&course.path));
}

#[actix_web::test]
async fn two_confirmations_at_the_same_moment_link_once() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let browser = app.browser(learner).await;
    let launch = Waiting::start(&app, &fixture.launch).await;
    let (first, second) = tokio::join!(
        launch.confirm(&browser, learner),
        launch.confirm(&browser, learner)
    );
    let expected = opened(&fixture.path);
    assert!(first == expected || second == expected);
    for step in [first, second] {
        if step != expected {
            assert_refused(&step, LtiErrorCode::LaunchExpired);
        }
    }
    let conn = &mut connection().await;
    let links =
        lti_user_links::get_by_registration_including_removed(conn, fixture.registration_id)
            .await
            .unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].user_id, learner);
    assert_eq!(left_by_launches(learner).await, (1, 0, 0));
}

#[actix_web::test]
async fn one_launch_opens_one_picker() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let teacher = fixture.learner;
    fixture.link("7", teacher).await;
    let browser = app.browser(teacher).await;
    let launch = Waiting::start(&app, &fixture.picker_launch()).await;
    let (first, second) = tokio::join!(launch.open(&browser), launch.open(&browser));
    let is_first = first["status"] == "opened";
    let (one, none) = if is_first {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(one["status"], "opened", "{one}");
    assert_refused(&none, LtiErrorCode::LaunchExpired);
}

#[actix_web::test]
async fn the_picker_opens_once_the_account_is_linked() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let teacher = fixture.learner;
    let picker_launch = fixture.picker_launch();
    let browser = app.browser(teacher).await;
    let launch = Waiting::start(&app, &picker_launch).await;
    assert_eq!(launch.open(&browser).await["status"], "confirm_link");
    assert_eq!(fixture.linked_sub(teacher).await, None);
    let step = launch.confirm(&browser, teacher).await;
    assert_eq!(step["return_link"], Value::Null);
    let path = step["path"].as_str().unwrap();
    let code = path.strip_prefix("/lti/deep-link?code=").unwrap();
    let picking = deep_linking::take_picking(&app.store, &code.into(), teacher)
        .await
        .unwrap();
    assert_eq!(picking.launch_id, launch.launch_id);
    assert_eq!(
        serde_json::to_value(&picker_launch.content).unwrap(),
        serde_json::to_value(LaunchContent::Pick(picking.settings)).unwrap()
    );
    assert_eq!(logged(launch.launch_id).await.user_id, Some(teacher));
    // Choosing content must not count as opening an exam.
    assert_eq!(left_by_launches(teacher).await, (0, 0, 0));

    let other = app.browser(fixture.other).await;
    let step = Waiting::start(&app, &picker_launch)
        .await
        .open(&other)
        .await;
    assert_eq!(step["status"], "account_conflict");
    let step = Waiting::start(&app, &anonymous(&picker_launch))
        .await
        .open(&browser)
        .await;
    assert_eq!(step["status"], "anonymous");
}

#[actix_web::test]
async fn content_that_needs_an_account_asks_to_sign_in_and_keeps_the_code() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let join_code = CourseLaunch::insert(&fixture).await;
    let draft = CourseLaunch::insert_public(&fixture).await;
    draft.edit(|it| it.is_draft = true).await;
    let elsewhere = PendingLaunch {
        registration_id: Uuid::new_v4(),
        ..CourseLaunch::insert_public(&fixture).await.launch
    };
    for (case, launch) in [
        ("exam", &fixture.launch),
        ("join code", &join_code.launch),
        ("draft", &draft.launch),
        ("unknown platform", &elsewhere),
        ("picker", &fixture.picker_launch()),
    ] {
        let waiting = Waiting::start(&app, launch).await;
        for _ in 0..2 {
            assert_eq!(waiting.look(&app.guest()).await, sign_in_only(), "{case}");
        }
        let prefill = waiting.prefill(&app.guest()).await;
        assert_eq!(prefill["platform_name"], PLATFORM, "{case}");
    }
}

#[actix_web::test]
async fn a_launch_without_a_user_opens_only_what_anyone_may_read() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let browser = app.browser(learner).await;
    let guest = app.guest();
    let course = CourseLaunch::insert_public(&fixture).await;
    let read_only = json!({
        "status": "read_only",
        "reading": reading(&course.path),
        "is_preview_user": false,
    });
    let launch = Waiting::start(&app, &anonymous(&course.launch)).await;
    assert_eq!(launch.open(&browser).await, read_only);
    assert_eq!(launch.look(&guest).await, read_only);
    assert_eq!(left_by_launches(learner).await, (0, 0, 0));

    // Logging in would not help, so the learner is told at once.
    let launch = Waiting::start(&app, &anonymous(&fixture.launch)).await;
    let step = launch.look(&guest).await;
    assert_eq!(step["status"], "anonymous");
    let row = reference(&step).await;
    assert_eq!(row.error_code.as_deref(), Some("invalid_claims"));
    assert_eq!(row.user_id, None);
    assert_eq!(launch.look(&guest).await, sign_in_only());
    let launch = Waiting::start(&app, &anonymous(&fixture.launch)).await;
    assert_eq!(launch.open(&browser).await["status"], "anonymous");
    assert!(!fixture.is_eligible(learner).await);
}

#[actix_web::test]
async fn the_claimed_email_is_shown_only_when_there_is_no_name() {
    let app = TestApp::new().await;
    let mut fixture = Fixture::insert().await;
    // The email of an existing account, which must not make a difference.
    let taken = email_of(fixture.other).await;
    let browser = app.browser(fixture.learner).await;
    for (name, email, shown_name, shown_email) in [
        (Some("Maija"), Some(&*taken), Some("Maija"), None),
        (None, Some(&*taken), None, Some(&*taken)),
        (Some(" "), Some(&*taken), None, Some(&*taken)),
        (None, Some(" "), None, None),
        (None, None, None, None),
    ] {
        fixture.launch.identity = ClaimedIdentity {
            name: name.map(Into::into),
            email: email.map(Into::into),
            ..Default::default()
        };
        let launch = Waiting::start(&app, &fixture.launch).await;
        let step = launch.open(&browser).await;
        assert_eq!(step["user_id"], json!(fixture.learner), "{step}");
        assert_eq!(step["parties"]["platform_user_name"], json!(shown_name));
        assert_eq!(step["parties"]["platform_user_email"], json!(shown_email));
    }
    assert_eq!(fixture.linked_sub(fixture.other).await, None);
}

#[actix_web::test]
async fn the_sign_up_prefill_gives_only_name_and_email_and_spends_nothing() {
    let app = TestApp::new().await;
    let mut fixture = Fixture::insert().await;
    fixture.launch.identity = ClaimedIdentity {
        name: Some("Maija Mallikas".into()),
        given_name: Some(" Maija ".into()),
        family_name: Some(" ".into()),
        email: Some("maija@moodle.example.com".into()),
    };
    let launch = Waiting::start(&app, &fixture.launch).await;
    for _ in 0..2 {
        let expected = json!({
            "first_name": "Maija",
            "last_name": null,
            "email": "maija@moodle.example.com",
            "platform_name": PLATFORM,
        });
        assert_eq!(launch.prefill(&app.guest()).await, expected);
    }
    let answer = launch
        .send(&app.guest(), "/sign-up-prefill", json!({}))
        .await;
    assert_eq!(
        answer.headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert!(answer.cookies.is_empty());
}

#[actix_web::test]
async fn guessing_codes_is_rate_limited() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let guess = Waiting {
        code: "guess".to_string(),
        cookie: None,
        launch_id: Uuid::nil(),
    };
    let learner = app.browser(fixture.learner).await;
    let guest = app.guest();
    for (browser, path, quota) in [
        (&learner, "", CONTINUES_PER_MINUTE),
        (&guest, "/sign-up-prefill", ANONYMOUS_REQUESTS_PER_MINUTE),
    ] {
        let mut allowed = 0;
        // The quota refills while the loop runs, so more than it holds.
        for _ in 0..quota * 3 {
            let answer = guess.send(browser, path, json!({})).await;
            if answer.status != StatusCode::OK {
                assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
                break;
            }
            allowed += 1;
        }
        assert!((quota..quota * 3).contains(&allowed), "{path}: {allowed}");
    }
    // Another account has a quota of its own.
    let other = app.browser(fixture.other).await;
    let answer = guess.send(&other, "", json!({})).await;
    assert_eq!(answer.status, StatusCode::OK);
}
