//! The two terminal-state mails a student may get about a credit registration.
//!
//! There are exactly two, and each is sent at most once per ledger row. Idempotency lives in the
//! `credit_registrations.{action_needed,registered}_email_delivery_id` columns rather than in the
//! phase, so a re-tick, a restart or a row re-entering the state cannot mail twice. A
//! grade-improvement attempt is a new row and does get its own mail.

use std::collections::HashMap;

use headless_lms_utils::course_url::absolute_url;
use utoipa::ToSchema;

use crate::credit_registrations::{CreditRegistrationState, RegistrationScope};
use crate::email_deliveries::{EmailSendStatusReport, get_send_statuses};
use crate::email_templates::EmailTemplateType;
use crate::prelude::*;

/// How many mails one iteration queues.
pub const STUDENT_NOTIFICATION_LIMIT: i64 = 200;

/// Which of the two student mails a row is owed, or already holds.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditRegistrationNotificationKind {
    /// The student has to enrol: the study registry had no usable enrolment, or the row waits for a
    /// student number that only arrives once the student is on a roster.
    ActionNeeded,
    /// The credit is in the study registry, whether we put it there or found it already recorded.
    Registered,
}

impl CreditRegistrationNotificationKind {
    pub fn email_template_type(self) -> EmailTemplateType {
        match self {
            Self::ActionNeeded => EmailTemplateType::CreditRegistrationActionNeeded,
            Self::Registered => EmailTemplateType::CreditRegistrationRegistered,
        }
    }

    /// The mail a row in this state is owed or already holds; `None` for a state that gets neither
    /// mail. The single source of truth for the state -> mail mapping — both the queuing query below
    /// and the student-facing status endpoint derive from this rather than keeping their own copy.
    pub fn for_state(state: CreditRegistrationState) -> Option<Self> {
        match state {
            CreditRegistrationState::NoUsableEnrolment => Some(Self::ActionNeeded),
            _ if state.is_waiting_on_preconditions() => Some(Self::ActionNeeded),
            _ if CreditRegistrationState::SUCCESS_STATES.contains(&state) => Some(Self::Registered),
            _ => None,
        }
    }
}

/// The page a student follows a registration on, which the mails link to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationStatusPage {
    CourseModule { course_module_id: Uuid },
    Moocfi { moocfi_course_id: Uuid },
}

impl RegistrationStatusPage {
    /// The module's page, else the mooc.fi course's; `None` when the row has neither.
    pub fn from_ids(
        course_module_id: Option<Uuid>,
        moocfi_course_id: Option<Uuid>,
    ) -> Option<Self> {
        match (course_module_id, moocfi_course_id) {
            (Some(course_module_id), _) => Some(Self::CourseModule { course_module_id }),
            (None, Some(moocfi_course_id)) => Some(Self::Moocfi { moocfi_course_id }),
            (None, None) => None,
        }
    }

    /// The page's site-relative path.
    pub fn path(self) -> String {
        match self {
            Self::CourseModule { course_module_id } => {
                format!("/completion-registration/{course_module_id}")
            }
            Self::Moocfi { moocfi_course_id } => {
                format!("/completion-registration/mooc-fi/{moocfi_course_id}")
            }
        }
    }

    /// The page's absolute address under `base_url`.
    pub fn url(self, base_url: &str) -> String {
        absolute_url(base_url, &self.path())
    }
}

/// One row owed a mail, with everything the message renders.
#[derive(Debug, Clone, PartialEq)]
pub struct StudentNotificationToQueue {
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationNotificationKind,
    pub user_id: Uuid,
    pub status_page: RegistrationStatusPage,
    /// The course's name, or a mooc.fi code's.
    pub course_name: String,
    pub course_language_code: String,
    pub course_module_name: Option<String>,
    pub first_name: Option<String>,
    /// The credits frozen on the row, which may have been clamped to the enrolment's range, else the
    /// module's or target's.
    pub credits: Option<f32>,
    pub enrolment_link: Option<String>,
}

/// Claims the rows owed a mail, locking them until the caller's transaction ends, so callers must
/// pass a transaction. Never claims `cancelled`, `blocked` or any failure state: those get
/// nothing. Nor a `duplicate` or `not_improved` row whose student already has, or is owed, the
/// registered mail for another row of the module or target. A `pending` row is owed the
/// action-needed mail only while its student has no student number and
/// `is_account_linking_enabled`, since only then does enrolling lead to one. A mooc.fi target's row
/// is never owed it: those registrations only start when the student starts them on mooc.fi.
///
/// A row of a taken-over completion (`takeover_starts_at` in `credit_registration_subjects`) was
/// started without the student, so it is never owed the action-needed mail, and the registered
/// mail only for a credit we put in the registry ourselves.
///
/// A row whose completion awaits review is owed nothing until the review ends: the student's views
/// show that completion as not existing.
pub async fn claim_unnotified(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
    limit: i64,
    is_account_linking_enabled: bool,
) -> ModelResult<Vec<StudentNotificationToQueue>> {
    let res = sqlx::query!(
        r#"
SELECT cr.id AS "credit_registration_id!",
  cr.state AS "state!: CreditRegistrationState",
  cr.user_id AS "user_id!",
  cr.course_module_id,
  t.moocfi_course_id AS "moocfi_course_id?",
  COALESCE(c.name, code.name) AS "course_name!",
  COALESCE(c.language_code, t.language_code) AS "course_language_code!",
  cm.name AS "course_module_name?",
  ud.first_name AS "first_name?",
  COALESCE(cr.credits, cm.ects_credits, code.ects_credits) AS "credits?",
  NULLIF(
    TRIM(
      COALESCE(
        cm.completion_registration_link_override,
        code.enrolment_link
      )
    ),
    ''
  ) AS "enrolment_link?"
FROM credit_registrations cr
  JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
  LEFT JOIN courses c ON c.id = cr.course_id
  LEFT JOIN course_modules cm ON cm.id = cr.course_module_id
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
  LEFT JOIN external_credit_target_codes code ON code.id = cr.external_credit_target_code_id
  LEFT JOIN user_details ud ON ud.user_id = cr.user_id
  LEFT JOIN course_module_completions cmc ON cmc.id = cr.course_module_completion_id
WHERE cr.deleted_at IS NULL
  AND c.deleted_at IS NULL
  AND cm.deleted_at IS NULL
  AND t.deleted_at IS NULL
  AND cmc.needs_to_be_reviewed IS NOT TRUE
  AND (
    (
      cr.state = 'no_usable_enrolment'
      AND cr.external_credit_target_id IS NULL
      AND s.takeover_starts_at IS NULL
      AND cr.action_needed_email_delivery_id IS NULL
    )
    OR (
      cr.state = 'pending'
      AND cr.external_credit_target_id IS NULL
      AND s.takeover_starts_at IS NULL
      AND $7
      AND cr.action_needed_email_delivery_id IS NULL
      AND NOT EXISTS (
        SELECT 1
        FROM verified_student_numbers vsn
        WHERE vsn.user_id = cr.user_id
          AND vsn.deleted_at IS NULL
      )
    )
    OR (
      cr.state = ANY($5::credit_registration_state [])
      AND (
        s.takeover_starts_at IS NULL
        OR cr.state = 'registered'
      )
      AND cr.registered_email_delivery_id IS NULL
      -- A credit found already recorded is no news to a student told of one for the module.
      AND NOT (
        cr.state = ANY($6::credit_registration_state [])
        AND EXISTS (
          SELECT 1
          FROM credit_registrations told
          WHERE told.user_id = cr.user_id
            AND told.credit_unit_id = cr.credit_unit_id
            AND told.id <> cr.id
            AND told.deleted_at IS NULL
            AND (
              told.registered_email_delivery_id IS NOT NULL
              OR told.state = 'registered'
            )
        )
      )
    )
  )
  AND ($2::uuid IS NULL OR cr.course_id = $2)
  AND ($8::uuid IS NULL OR cr.external_credit_target_id = $8)
  AND ($3::uuid IS NULL OR cr.user_id = $3)
  AND (
    cardinality($4::uuid []) = 0
    OR cr.id = ANY($4::uuid [])
  )
ORDER BY cr.state_entered_at
FOR UPDATE OF cr SKIP LOCKED
LIMIT $1
        "#,
        limit,
        scope.course_id,
        scope.user_id,
        &scope.credit_registration_ids,
        &CreditRegistrationState::SUCCESS_STATES as &[CreditRegistrationState],
        &CreditRegistrationState::OTHER_SUCCESS_STATES as &[CreditRegistrationState],
        is_account_linking_enabled,
        scope.external_credit_target_id,
    )
    .fetch_all(conn)
    .await?;

    Ok(res
        .into_iter()
        .filter_map(|row| {
            let status_page =
                RegistrationStatusPage::from_ids(row.course_module_id, row.moocfi_course_id)?;
            Some((row, status_page))
        })
        .map(|(row, status_page)| StudentNotificationToQueue {
            kind: CreditRegistrationNotificationKind::for_state(row.state)
                .unwrap_or(CreditRegistrationNotificationKind::Registered),
            credit_registration_id: row.credit_registration_id,
            user_id: row.user_id,
            status_page,
            course_name: row.course_name,
            course_language_code: row.course_language_code,
            course_module_name: row.course_module_name,
            first_name: row.first_name,
            credits: row.credits,
            enrolment_link: row.enrolment_link,
        })
        .collect())
}

/// Records which delivery carries the mail, which is also what takes the row out of the queue.
pub async fn set_email_delivery_id(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
    kind: CreditRegistrationNotificationKind,
    email_delivery_id: Uuid,
) -> ModelResult<()> {
    let action_needed = kind == CreditRegistrationNotificationKind::ActionNeeded;
    sqlx::query!(
        r#"
UPDATE credit_registrations
SET action_needed_email_delivery_id = CASE
    WHEN $3 THEN $2
    ELSE action_needed_email_delivery_id
  END,
  registered_email_delivery_id = CASE
    WHEN $3 THEN registered_email_delivery_id
    ELSE $2
  END
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        credit_registration_id,
        email_delivery_id,
        action_needed,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// One queued student mail and what we can honestly say about it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistrationNotificationEmail {
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationNotificationKind,
    /// The delivery the registration is pinned to. Stable for the life of the row: it is what stops a
    /// second mail of this kind, so a changed id here means the guard was bypassed.
    pub email_delivery_id: Uuid,
    pub send_status: EmailSendStatusReport,
}

/// The mails queued for these rows, for the student, teacher and admin views that report on them.
/// A row with neither mail queued yet contributes nothing.
pub async fn get_for_registrations(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<RegistrationNotificationEmail>> {
    let rows = sqlx::query!(
        r#"
SELECT id,
  action_needed_email_delivery_id,
  registered_email_delivery_id
FROM credit_registrations
WHERE id = ANY($1::uuid [])
  AND deleted_at IS NULL
  AND (
    action_needed_email_delivery_id IS NOT NULL
    OR registered_email_delivery_id IS NOT NULL
  )
        "#,
        credit_registration_ids
    )
    .fetch_all(&mut *conn)
    .await?;

    let delivery_ids: Vec<Uuid> = rows
        .iter()
        .flat_map(|row| {
            [
                row.action_needed_email_delivery_id,
                row.registered_email_delivery_id,
            ]
        })
        .flatten()
        .collect();
    let reports: HashMap<Uuid, EmailSendStatusReport> =
        get_send_statuses(conn, &delivery_ids).await?;

    let mut res = Vec::new();
    for row in rows {
        for (kind, delivery_id) in [
            (
                CreditRegistrationNotificationKind::ActionNeeded,
                row.action_needed_email_delivery_id,
            ),
            (
                CreditRegistrationNotificationKind::Registered,
                row.registered_email_delivery_id,
            ),
        ] {
            let Some((delivery_id, report)) =
                delivery_id.and_then(|id| reports.get(&id).map(|report| (id, report)))
            else {
                continue;
            };
            res.push(RegistrationNotificationEmail {
                credit_registration_id: row.id,
                kind,
                email_delivery_id: delivery_id,
                send_status: report.clone(),
            });
        }
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::course_module_completions::{NewCourseModuleCompletionSeed, insert_seed_row};
    use crate::credit_registrations::{
        NewCreditRegistration, NewRegistrationSubject, PayloadSnapshot, Transition,
    };
    use crate::library::credit_registration::account_linking::registerable_completion_courses_by_account_email;
    use crate::library::credit_registration::takeover::TAKEOVER_WAIT;
    use crate::test_helper::*;

    /// How a test completion came to be on the push path.
    #[derive(Clone, Copy)]
    enum Ownership {
        Flagged,
        TakenOver,
    }

    async fn completion(
        conn: &mut PgConnection,
        user: Uuid,
        course: Uuid,
        course_module: Uuid,
        ownership: Ownership,
    ) -> Uuid {
        let (register_credits_via_suotar, taken_over_at) = match ownership {
            Ownership::Flagged => (true, None),
            Ownership::TakenOver => (
                false,
                Some(Utc::now() - TAKEOVER_WAIT - TimeDelta::hours(1)),
            ),
        };
        insert_seed_row(
            conn,
            &NewCourseModuleCompletionSeed {
                course_id: course,
                course_module_id: course_module,
                user_id: user,
                completion_date: Some(Utc::now() - TimeDelta::days(30)),
                completion_language: Some("en".to_string()),
                eligible_for_ects: Some(true),
                email: Some("student@example.com".to_string()),
                grade: Some(4),
                passed: Some(true),
                prerequisite_modules_completed: Some(true),
                needs_to_be_reviewed: Some(false),
                register_credits_via_suotar,
                taken_over_at,
            },
        )
        .await
        .unwrap()
    }

    async fn row_in_state(
        conn: &mut PgConnection,
        user: Uuid,
        course: Uuid,
        instance: Uuid,
        course_module: Uuid,
        ownership: Ownership,
        state: CreditRegistrationState,
    ) -> Uuid {
        let completion_id = completion(conn, user, course, course_module, ownership).await;
        let id = crate::credit_registrations::insert(
            conn,
            PKeyPolicy::Generate,
            &NewCreditRegistration {
                subject: NewRegistrationSubject::CourseModule {
                    course_module_completion_id: completion_id,
                    course_id: course,
                    course_module_id: course_module,
                    course_instance_id: instance,
                },
                user_id: user,
                attempt_number: 1,
            },
            None,
        )
        .await
        .unwrap();
        if CreditRegistrationState::SUCCESS_STATES.contains(&state) {
            let student_number = user.simple().to_string()[..9].to_string();
            crate::credit_registrations::set_payload_snapshot(
                conn,
                id,
                &PayloadSnapshot {
                    student_number: DbSecret::new(student_number.clone()),
                    sisu_person_id: Some(DbSecret::new(format!("hy-hlo-{student_number}"))),
                    uh_course_code: "CRS-101".to_string(),
                    selected_enrolment_id: Some("otm-900000201-degree".to_string()),
                    selected_enrolment_kind: Some("degree".to_string()),
                    selected_enrolment_realisation_id: Some("hy-opt-cur-1".to_string()),
                    selected_enrolment_realisation_name: None,
                    attained_at: Utc::now(),
                    attainment_language: "en".to_string(),
                    grade_scale_id: "sis-0-5".to_string(),
                    grade_id: "4".to_string(),
                    credits: 5.0,
                },
            )
            .await
            .unwrap();
        }
        if state != CreditRegistrationState::Pending {
            crate::credit_registrations::transition(conn, id, &Transition::planted(state))
                .await
                .unwrap();
        }
        id
    }

    async fn claimed_kinds(
        conn: &mut PgConnection,
        course: Uuid,
    ) -> Vec<CreditRegistrationNotificationKind> {
        claim_unnotified(
            conn,
            &RegistrationScope::for_course(course),
            STUDENT_NOTIFICATION_LIMIT,
            true,
        )
        .await
        .unwrap()
        .into_iter()
        .map(|mail| mail.kind)
        .collect()
    }

    #[tokio::test]
    async fn a_taken_over_row_never_gets_the_action_needed_mail() {
        for state in [
            CreditRegistrationState::Pending,
            CreditRegistrationState::NoUsableEnrolment,
        ] {
            insert_data!(:tx, :user, :org, :course, :instance, :course_module);
            row_in_state(
                tx.as_mut(),
                user,
                course,
                instance.id,
                course_module.id,
                Ownership::TakenOver,
                state,
            )
            .await;
            assert!(claimed_kinds(tx.as_mut(), course).await.is_empty());

            insert_data!(tx: tx; user: flagged_student);
            row_in_state(
                tx.as_mut(),
                flagged_student,
                course,
                instance.id,
                course_module.id,
                Ownership::Flagged,
                state,
            )
            .await;
            assert_eq!(
                claimed_kinds(tx.as_mut(), course).await,
                vec![CreditRegistrationNotificationKind::ActionNeeded]
            );
        }
    }

    #[tokio::test]
    async fn a_taken_over_row_gets_the_registered_mail_only_for_its_own_registration() {
        insert_data!(:tx, :user, :org, :course, :instance, :course_module);
        row_in_state(
            tx.as_mut(),
            user,
            course,
            instance.id,
            course_module.id,
            Ownership::TakenOver,
            CreditRegistrationState::Duplicate,
        )
        .await;
        assert!(claimed_kinds(tx.as_mut(), course).await.is_empty());

        insert_data!(tx: tx; user: registered_student);
        row_in_state(
            tx.as_mut(),
            registered_student,
            course,
            instance.id,
            course_module.id,
            Ownership::TakenOver,
            CreditRegistrationState::Registered,
        )
        .await;
        assert_eq!(
            claimed_kinds(tx.as_mut(), course).await,
            vec![CreditRegistrationNotificationKind::Registered]
        );
    }

    #[tokio::test]
    async fn a_taken_over_completion_never_makes_its_student_a_late_completer() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        crate::course_modules::update_uh_course_code(
            tx.as_mut(),
            course_module.id,
            Some("CRS-101".to_string()),
        )
        .await
        .unwrap();
        let since = Utc::now() - TimeDelta::days(365);
        let taken_over_email = crate::user_details::get_user_details_by_user_id(tx.as_mut(), user)
            .await
            .unwrap()
            .email
            .to_lowercase();
        completion(
            tx.as_mut(),
            user,
            course,
            course_module.id,
            Ownership::TakenOver,
        )
        .await;
        insert_data!(tx: tx; user: flagged_student);
        let flagged_email =
            crate::user_details::get_user_details_by_user_id(tx.as_mut(), flagged_student)
                .await
                .unwrap()
                .email
                .to_lowercase();
        completion(
            tx.as_mut(),
            flagged_student,
            course,
            course_module.id,
            Ownership::Flagged,
        )
        .await;

        let courses_by_email = registerable_completion_courses_by_account_email(
            tx.as_mut(),
            &[course],
            since,
            &[taken_over_email.clone(), flagged_email.clone()],
        )
        .await
        .unwrap();
        assert!(!courses_by_email.contains_key(&taken_over_email));
        assert!(courses_by_email.contains_key(&flagged_email));
    }
}
