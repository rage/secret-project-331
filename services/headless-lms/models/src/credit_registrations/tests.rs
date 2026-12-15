use std::collections::HashSet;

use super::*;
use crate::course_module_completions::{CourseModuleCompletionGranter, NewCourseModuleCompletion};
use crate::credit_registration_events::CreditRegistrationEventKind;
use crate::prelude::*;
use crate::test_helper::*;

/// Checked over every pair the table allows rather than read off each arm: these are the
/// properties the pipeline is built on, and an edge added in the wrong arm breaks one of them
/// while still looking plausible where it was written.
#[test]
fn the_edge_table_keeps_the_machines_invariants() {
    use CreditRegistrationState as State;
    let import_claims = [State::CheckingEnrolment, State::Submitting];
    for from in State::ALL {
        if from.is_terminal() || from == State::Misregistered {
            assert!(
                from.allowed_targets().is_empty(),
                "{from:?} is not the pipeline's to move"
            );
        }
        for &to in from.allowed_targets() {
            assert_ne!(from, to, "{from:?}: staying put is not an edge");
            if State::IN_FLIGHT_STATES.contains(&from) {
                assert!(
                    !import_claims.contains(&to),
                    "{from:?} -> {to:?} would let a second request out for a submission the \
                     study registry may already hold"
                );
            }
            if to == State::Submitting {
                assert_eq!(from, State::CheckingEnrolment, "only import may submit");
            }
            if to == State::Registered {
                assert!(
                    State::IN_FLIGHT_STATES.contains(&from),
                    "{from:?} -> registered: only an answer about a sent submission registers a \
                     row"
                );
            }
        }
    }
}

#[test]
fn success_states_const_matches_is_success() {
    let from_const: Vec<CreditRegistrationState> = CreditRegistrationState::SUCCESS_STATES.to_vec();
    let from_predicate: Vec<CreditRegistrationState> = CreditRegistrationState::ALL
        .into_iter()
        .filter(|state| state.is_success())
        .collect();
    assert_eq!(from_const, from_predicate);
}

async fn insert_registration(
    conn: &mut PgConnection,
    user: Uuid,
    course: Uuid,
    course_instance: Uuid,
    course_module: Uuid,
) -> Uuid {
    let completion = crate::course_module_completions::insert(
        conn,
        PKeyPolicy::Generate,
        &NewCourseModuleCompletion {
            course_id: course,
            course_module_id: course_module,
            user_id: user,
            completion_date: Utc::now(),
            completion_registration_attempt_date: None,
            completion_language: "en".to_string(),
            eligible_for_ects: true,
            email: "student@example.com".to_string(),
            grade: Some(4),
            passed: true,
        },
        CourseModuleCompletionGranter::Automatic,
    )
    .await
    .unwrap();

    insert(
        conn,
        PKeyPolicy::Generate,
        &NewCreditRegistration {
            subject: NewRegistrationSubject::CourseModule {
                course_module_completion_id: completion.id,
                course_id: course,
                course_module_id: course_module,
                course_instance_id: course_instance,
            },
            user_id: user,
            attempt_number: 1,
        },
        None,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn transition_stamps_state_entered_at_and_writes_an_event() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    let before = get_by_id(tx.as_mut(), id).await.unwrap();

    let after = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::ReadyToSubmit),
    )
    .await
    .unwrap();

    assert_eq!(after.state, CreditRegistrationState::ReadyToSubmit);
    assert!(after.state_entered_at > before.state_entered_at);

    let events = crate::credit_registration_events::get_by_registration_id(tx.as_mut(), id)
        .await
        .unwrap();
    // One transaction, so the two share `created_at` and their order is not asserted.
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .any(|event| event.kind == CreditRegistrationEventKind::Created)
    );
    let change = events
        .iter()
        .find(|event| event.kind == CreditRegistrationEventKind::StateChanged)
        .unwrap();
    assert_eq!(change.from_state, Some(CreditRegistrationState::Pending));
    assert_eq!(
        change.to_state,
        Some(CreditRegistrationState::ReadyToSubmit)
    );
}

#[tokio::test]
async fn consecutive_state_changes_stay_ordered_inside_one_transaction() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;

    let first = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::ReadyToSubmit),
    )
    .await
    .unwrap();
    let second = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::CheckingEnrolment),
    )
    .await
    .unwrap();
    assert!(second.state_entered_at > first.state_entered_at);
}

#[tokio::test]
async fn transition_stamps_lifecycle_timestamps() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;

    let checking = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::CheckingEnrolment),
    )
    .await
    .unwrap();
    assert!(checking.enrolment_checked_at.is_none());
    assert!(checking.submitted_at.is_none());
    assert!(checking.terminal_at.is_none());

    // Leaving checking_enrolment is what stamps enrolment_checked_at.
    let submitting = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::Submitting),
    )
    .await
    .unwrap();
    assert!(submitting.enrolment_checked_at.is_some());
    assert!(submitting.submitted_at.is_some());
    assert!(submitting.registered_at.is_none());
    assert!(submitting.terminal_at.is_none());

    let registered = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::Registered),
    )
    .await
    .unwrap();
    assert!(registered.registered_at.is_some());
    assert!(registered.terminal_at.is_some());
    assert_eq!(registered.submitted_at, submitting.submitted_at);
    assert_eq!(
        registered.enrolment_checked_at,
        submitting.enrolment_checked_at
    );
}

#[tokio::test]
async fn terminal_at_holds_between_terminal_states_and_clears_on_a_retry() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;

    let first = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::Cancelled),
    )
    .await
    .unwrap();
    let terminal_at = first.terminal_at.unwrap();

    let second = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::FailedPermanent),
    )
    .await
    .unwrap();
    assert_eq!(second.terminal_at, Some(terminal_at));

    let retried = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::ReadyToSubmit),
    )
    .await
    .unwrap();
    assert_eq!(retried.terminal_at, None);
}

#[tokio::test]
async fn starting_to_wait_for_an_enrolment_again_clears_a_dismissed_banner() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;

    transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::NoUsableEnrolment),
    )
    .await
    .unwrap();
    dismiss_enrolment_banner(tx.as_mut(), id, user)
        .await
        .unwrap();
    assert!(
        get_by_id(tx.as_mut(), id)
            .await
            .unwrap()
            .enrolment_banner_dismissed_at
            .is_some()
    );

    // A check that finds none again is the same enrolment problem, not a fresh one.
    let rechecked = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::NoUsableEnrolment),
    )
    .await
    .unwrap();
    assert!(rechecked.enrolment_banner_dismissed_at.is_some());

    transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::Pending),
    )
    .await
    .unwrap();
    let back = transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::NoUsableEnrolment),
    )
    .await
    .unwrap();
    assert_eq!(back.enrolment_banner_dismissed_at, None);
}

#[tokio::test]
async fn transition_carries_the_error_and_leaves_the_admin_flag_alone_unless_asked() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    set_needs_admin_attention(tx.as_mut(), id, AdminAttention::Raise)
        .await
        .unwrap();

    let failed = transition(
        tx.as_mut(),
        id,
        &Transition {
            error_code: Some(CreditRegistrationErrorCode::EnrolmentNotFound),
            error_message: Some("no accepted enrolment".to_string()),
            ..Transition::planted(CreditRegistrationState::FailedPermanent)
        },
    )
    .await
    .unwrap();
    assert_eq!(
        failed.error_code,
        Some(CreditRegistrationErrorCode::EnrolmentNotFound)
    );
    assert!(failed.needs_admin_attention);

    let resolved = transition(
        tx.as_mut(),
        id,
        &Transition {
            needs_admin_attention: Some(AdminAttention::Clear),
            ..Transition::planted(CreditRegistrationState::ReadyToSubmit)
        },
    )
    .await
    .unwrap();
    assert!(!resolved.needs_admin_attention);
    assert_eq!(resolved.error_code, None);
}

#[tokio::test]
async fn a_transition_expecting_a_stale_prior_state_is_refused() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;

    transition(
        tx.as_mut(),
        id,
        &Transition::planted(CreditRegistrationState::Blocked),
    )
    .await
    .unwrap();

    // As if a caller had claimed the row into `resolving_enrolment` and, after an await, is
    // writing back based on that now-stale snapshot: the row moved to `blocked` in between.
    let refused = transition(
        tx.as_mut(),
        id,
        &Transition {
            expected_from_state: Some(CreditRegistrationState::ResolvingEnrolment),
            ..Transition::planted(CreditRegistrationState::CheckingEnrolment)
        },
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(
        get_by_id(tx.as_mut(), id).await.unwrap().state,
        CreditRegistrationState::Blocked
    );
}

/// The student's "Yes, I have enrolled" press on the registration's completion.
async fn press_enrolled(conn: &mut PgConnection, user: Uuid, registration_id: Uuid) -> SubjectId {
    let registration = get_by_id(conn, registration_id).await.unwrap();
    let subject = SubjectId::CourseModuleCompletion(registration.subject_id);
    crate::credit_registration_enrolment_routes::set_answers(
        conn,
        subject,
        user,
        &crate::credit_registration_enrolment_routes::EnrolmentAnswers {
            route: crate::credit_registration_enrolment_routes::CreditRegistrationEnrolmentRoute::UniversityOfHelsinki,
            has_finnish_personal_identity_code: None,
            need: None,
            identification: None,
            need_after_reconsider: None,
        },
    )
    .await
    .unwrap();
    crate::credit_registration_enrolment_routes::set_enrolment_confirmed(
        conn,
        subject,
        Some(Utc::now()),
    )
    .await
    .unwrap();
    subject
}

#[tokio::test]
async fn a_verdict_answers_the_press_until_the_student_presses_again() {
    use crate::credit_registration_verdicts::{
        self as verdicts, CreditRegistrationVerdictKind, NewCreditRegistrationVerdict,
    };
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    let subject = press_enrolled(tx.as_mut(), user, id).await;
    assert_eq!(
        verdicts::get_standing_press_registration_ids(tx.as_mut(), &[id])
            .await
            .unwrap(),
        vec![id]
    );

    verdicts::insert(
        tx.as_mut(),
        &NewCreditRegistrationVerdict {
            credit_registration_id: id,
            kind: CreditRegistrationVerdictKind::NotEnrolled,
            recorded_by_user_id: user,
            message: Some("  "),
            wrong_course: None,
        },
    )
    .await
    .unwrap();
    let standing = verdicts::get_standing_by_registration_ids(tx.as_mut(), &[id])
        .await
        .unwrap();
    assert_eq!(standing.len(), 1);
    assert_eq!(standing[0].message, None);
    assert!(
        verdicts::has_standing_by_subject(tx.as_mut(), subject)
            .await
            .unwrap()
    );
    assert!(
        verdicts::get_standing_press_registration_ids(tx.as_mut(), &[id])
            .await
            .unwrap()
            .is_empty()
    );

    assert_eq!(
        verdicts::clear_standing_by_subject(tx.as_mut(), subject)
            .await
            .unwrap(),
        1
    );
    assert!(
        !verdicts::has_standing_by_subject(tx.as_mut(), subject)
            .await
            .unwrap()
    );
    assert_eq!(
        verdicts::get_standing_press_registration_ids(tx.as_mut(), &[id])
            .await
            .unwrap(),
        vec![id]
    );
    // The history keeps the cleared verdict.
    assert_eq!(
        verdicts::get_by_registration_ids(tx.as_mut(), &[id])
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn a_withdrawn_verdict_stops_standing_and_a_second_withdraw_finds_nothing() {
    use crate::credit_registration_verdicts::{
        self as verdicts, CreditRegistrationVerdictKind, NewCreditRegistrationVerdict,
    };
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    press_enrolled(tx.as_mut(), user, id).await;
    verdicts::insert(
        tx.as_mut(),
        &NewCreditRegistrationVerdict {
            credit_registration_id: id,
            kind: CreditRegistrationVerdictKind::WrongCourse,
            recorded_by_user_id: user,
            message: None,
            wrong_course: Some("TKT10002"),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        verdicts::get_standing_registration_ids(
            tx.as_mut(),
            &[CreditRegistrationVerdictKind::WrongCourse]
        )
        .await
        .unwrap(),
        vec![id]
    );

    let withdrawn = verdicts::withdraw_standing(tx.as_mut(), id, user)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(withdrawn.withdrawn_by_user_id, Some(user));
    assert!(
        verdicts::get_standing_by_registration_ids(tx.as_mut(), &[id])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        verdicts::withdraw_standing(tx.as_mut(), id, user)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn an_old_account_case_stands_until_the_waiting_account_links_a_number() {
    use crate::credit_registration_old_account_cases::{
        self as cases, NewOldAccountCase, SamePersonConfidence,
    };
    use crate::verified_student_numbers::{
        NewVerifiedStudentNumber, StudentNumberVerificationMethod,
    };
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let id = insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    let old_user = crate::users::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        "old-account@example.com",
        None,
        None,
    )
    .await
    .unwrap();
    let before = cases::count_standing_accounts(tx.as_mut()).await.unwrap();
    cases::insert(
        tx.as_mut(),
        &NewOldAccountCase {
            credit_registration_id: id,
            user_id: user,
            old_user_id: old_user,
            course_code: " TKT10001 ",
            confidence: SamePersonConfidence::StaffJudgment,
            sent_by_user_id: user,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        cases::count_standing_accounts(tx.as_mut()).await.unwrap(),
        before + 1
    );
    assert_eq!(
        cases::get_standing_course_codes_by_old_user(tx.as_mut(), old_user)
            .await
            .unwrap(),
        vec!["TKT10001".to_string()]
    );

    crate::verified_student_numbers::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        &NewVerifiedStudentNumber {
            user_id: user,
            student_number: DbSecret::new("012345678"),
            sisu_person_id: DbSecret::new("hy-hlo-old-account-test"),
            first_names: None,
            last_name: None,
            verified_via: StudentNumberVerificationMethod::EmailedLink,
            verified_via_email: Some(DbSecret::new("student@helsinki.example.com")),
            linked_by_user_id: None,
            link_reason: None,
            verified_from_course_id: None,
        },
    )
    .await
    .unwrap();
    assert!(
        cases::get_standing_by_user_ids(tx.as_mut(), &[user])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        cases::count_standing_accounts(tx.as_mut()).await.unwrap(),
        before
    );
}

#[tokio::test]
async fn a_phase_section_and_the_list_narrowed_to_it_hold_the_same_rows() {
    insert_data!(:tx, :user, :org, :course, :instance, :course_module);
    let misconfigured_module = crate::course_modules::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        &crate::course_modules::NewCourseModule::new(
            course,
            Some("misconfigured".to_string()),
            998,
        ),
    )
    .await
    .unwrap();
    let needing =
        insert_registration(tx.as_mut(), user, course, instance.id, course_module.id).await;
    let explained = insert_registration(
        tx.as_mut(),
        user,
        course,
        instance.id,
        misconfigured_module.id,
    )
    .await;
    for id in [needing, explained] {
        transition(
            tx.as_mut(),
            id,
            &Transition {
                error_code: Some(CreditRegistrationErrorCode::CourseCodeNotFound),
                needs_admin_attention: Some(AdminAttention::Raise),
                ..Transition::planted(CreditRegistrationState::FailedPermanent)
            },
        )
        .await
        .unwrap();
    }
    let rules = AttentionRules {
        thresholds: StuckThresholds::CURRENT,
        account_linking_since: None,
        blocking: BlockingProblems {
            misconfigured_module_ids: vec![misconfigured_module.id],
            ..BlockingProblems::default()
        },
    };

    let rows = get_attention_items(tx.as_mut(), &rules, Some(&[needing, explained]))
        .await
        .unwrap();
    let explained_row = rows.iter().find(|row| row.id == explained).unwrap();
    let phase = explained_row.position().step.phase();
    assert!(matches!(
        explained_row.section(&rules.blocking),
        AttentionSection::Problem(_)
    ));
    let section_ids: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.section(&rules.blocking) == AttentionSection::Phase(phase))
        .map(|row| row.id)
        .collect();
    assert_eq!(section_ids, vec![needing]);

    let selected_ids: Vec<Uuid> = rows
        .iter()
        .filter(|row| {
            row.section(&rules.blocking)
                .is_selected_by(AttentionSectionSelector::Phase(phase))
        })
        .map(|row| row.id)
        .collect();
    let listed = get_admin_facing(
        tx.as_mut(),
        &AdminCreditRegistrationFilters {
            credit_registration_ids: Some(&selected_ids),
            include_superseded: true,
            ..AdminCreditRegistrationFilters::default()
        },
        AdminCreditRegistrationSort::Created,
        100,
        0,
    )
    .await
    .unwrap();
    assert_eq!(listed.len(), section_ids.len());
    assert_eq!(listed.first().map(|row| row.total_count), Some(1));
    assert_eq!(listed[0].id, needing);

    let reacted_section_ids =
        |rows: &[AttentionRegistration], reacted_ids: &HashSet<Uuid>, reacted| {
            rows.iter()
                .filter(|row| {
                    row.section(&rules.blocking)
                        .is_selected_by(AttentionSectionSelector::Phase(phase))
                        && reacted_ids.contains(&row.id) == reacted
                })
                .map(|row| row.id)
                .collect::<Vec<Uuid>>()
        };
    let reacted_ids = get_reacted_ids(tx.as_mut(), &rows).await.unwrap();
    assert_eq!(
        reacted_section_ids(&rows, &reacted_ids, false),
        vec![needing]
    );
    assert!(reacted_section_ids(&rows, &reacted_ids, true).is_empty());

    crate::credit_registration_admin_actions::record(
        tx.as_mut(),
        &crate::credit_registration_admin_actions::NewCreditRegistrationAdminAction {
            target_id: Some(needing),
            reason: Some("Asked the teacher.".to_string()),
            ..crate::credit_registration_admin_actions::NewCreditRegistrationAdminAction::new(
                crate::credit_registration_admin_actions::CreditRegistrationAdminAction::AddNote,
                crate::credit_registration_admin_actions::CreditRegistrationAdminActionTarget::CreditRegistration,
                user,
                crate::credit_registration_admin_actions::GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await
    .unwrap();
    // The note's created_at is the transaction's now(), which precedes the phase start the
    // transition took from clock_timestamp().
    let mut rows = rows;
    for row in &mut rows {
        row.phase_started_at -= chrono::TimeDelta::days(1);
    }
    let reacted_ids = get_reacted_ids(tx.as_mut(), &rows).await.unwrap();
    let reacted = reacted_section_ids(&rows, &reacted_ids, true);
    assert_eq!(reacted, vec![needing]);
    assert!(reacted_section_ids(&rows, &reacted_ids, false).is_empty());
    let listed = get_admin_facing(
        tx.as_mut(),
        &AdminCreditRegistrationFilters {
            credit_registration_ids: Some(&reacted),
            include_superseded: true,
            ..AdminCreditRegistrationFilters::default()
        },
        AdminCreditRegistrationSort::Created,
        100,
        0,
    )
    .await
    .unwrap();
    assert_eq!(
        listed.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![needing]
    );
}
