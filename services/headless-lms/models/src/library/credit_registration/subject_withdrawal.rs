//! Why a ledger row's completion is withdrawn: no longer ours to register, so the row can never be
//! sent and cancelling it is the only way out.
//!
//! The reasons mirror the cases of `credit_registration_subjects.is_withdrawn`; a case added there
//! needs one here too.

use std::collections::HashMap;

use utoipa::ToSchema;

use crate::credit_registrations::CreditRegistrationState;
use crate::prelude::*;

use super::preconditions::cancels_on_withdrawal;

/// Why a completion stopped being ours to register.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SubjectWithdrawalReason {
    /// The course module completion or the mooc.fi completion was deleted.
    CompletionDeleted,
    /// mooc.fi stopped returning the completion.
    MissingUpstream,
    /// Another organization registered it on mooc.fi.
    RegisteredUpstream,
    /// An earlier completion with the same grade is already registered under the same course code.
    RegisteredEquivalent,
    /// Dated before the target was delegated to us, and not taken over.
    NotTakenOver,
    /// Dated before the delegation and registered on mooc.fi under our organization without a
    /// submission of ours: a registrar sharing the organization did it.
    RegisteredUnderOurOrganization,
    /// The mooc.fi course was deleted.
    TargetDeleted,
    /// The course code was deleted from the mooc.fi course.
    CodeDeleted,
    /// The completion's tier is below the code's minimum tier.
    TierBelowMinimum,
}

/// A withdrawn completion behind a ledger row.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, ToSchema)]
pub struct SubjectWithdrawal {
    /// `None` only if the view gained a case this module does not name yet.
    pub reason: Option<SubjectWithdrawalReason>,
    /// On `registered_equivalent`: our registration of the equivalent completion under the same
    /// course code that succeeded, if we have one.
    pub registered_equivalent_credit_registration_id: Option<Uuid>,
    /// The row is in a state the preconditions cancel a withdrawn row from, so an admin cancels it
    /// too. Not a settled row, nor one whose submission may stand in Sisu.
    pub is_cancellable: bool,
}

/// `reason` as a sentence for a row's timeline.
pub fn message(reason: Option<SubjectWithdrawalReason>) -> &'static str {
    use SubjectWithdrawalReason as Reason;
    match reason {
        Some(Reason::CompletionDeleted) => "The completion was deleted.",
        Some(Reason::MissingUpstream) => "mooc.fi no longer has this completion.",
        Some(Reason::RegisteredUpstream) => {
            "Another organization has already registered this completion on mooc.fi."
        }
        Some(Reason::RegisteredEquivalent) => {
            "An earlier completion with the same grade is already registered under this course code."
        }
        Some(Reason::NotTakenOver) => {
            "The completion is from before the cutoff, so it is registered on mooc.fi, not here."
        }
        Some(Reason::RegisteredUnderOurOrganization) => {
            "This completion is already registered on mooc.fi under our organization, but it \
             was not sent from here."
        }
        Some(Reason::TargetDeleted) => "The mooc.fi course was deleted.",
        Some(Reason::CodeDeleted) => "The course code was deleted from the mooc.fi course.",
        Some(Reason::TierBelowMinimum) => {
            "The completion's tier is below the minimum tier of the course code."
        }
        None => "The completion can no longer be registered here.",
    }
}

/// The withdrawal of the row's completion; `None` when the completion is not withdrawn.
pub async fn get_for_registration(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
) -> ModelResult<Option<SubjectWithdrawal>> {
    Ok(get_by_registration_ids(conn, &[credit_registration_id])
        .await?
        .remove(&credit_registration_id))
}

/// [`get_for_registration`] for many rows; rows whose completion is not withdrawn are left out.
pub async fn get_by_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, SubjectWithdrawal>> {
    let rows = sqlx::query!(
        r#"
SELECT cr.id,
  cr.state AS "state: CreditRegistrationState",
  COALESCE(cmc.deleted_at, ec.deleted_at) IS NOT NULL AS "completion_deleted!",
  ec.upstream_missing_at IS NOT NULL AS "missing_upstream!",
  ec.registered_upstream_at IS NOT NULL AS "registered_upstream!",
  s.registered_equivalent_moocfi_completion_id IS NOT NULL AS "registered_equivalent!",
  COALESCE(
    ec.completion_date < t.delegated_at
    AND (ec.taken_over_at <= now()) IS NOT TRUE,
    FALSE
  ) AS "not_taken_over!",
  COALESCE(
    ec.completion_date < t.delegated_at
    AND ec.reported_at IS NOT NULL
    AND NOT EXISTS (
      SELECT 1
      FROM credit_registrations sent
      WHERE sent.subject_id = ec.id
        AND sent.submitted_at IS NOT NULL
        AND sent.deleted_at IS NULL
    ),
    FALSE
  ) AS "registered_under_our_organization!",
  t.deleted_at IS NOT NULL AS "target_deleted!",
  code.deleted_at IS NOT NULL AS "code_deleted!",
  COALESCE(
    code.minimum_tier IS NOT NULL
    AND (ec.tier >= code.minimum_tier) IS NOT TRUE,
    FALSE
  ) AS "tier_below_minimum!",
  (
    SELECT equivalent_cr.id
    FROM external_completions equivalent
      JOIN credit_registrations equivalent_cr ON equivalent_cr.subject_id = equivalent.id
    WHERE equivalent.moocfi_completion_id = s.registered_equivalent_moocfi_completion_id
      AND equivalent.user_id = cr.user_id
      AND UPPER(TRIM(equivalent_cr.uh_course_code)) = UPPER(TRIM(cr.uh_course_code))
      AND equivalent_cr.deleted_at IS NULL
      AND equivalent_cr.superseded_by_id IS NULL
      AND equivalent_cr.state = ANY($2::credit_registration_state [])
    ORDER BY equivalent_cr.created_at DESC
    LIMIT 1
  ) AS registered_equivalent_credit_registration_id
FROM credit_registrations cr
  JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
  LEFT JOIN course_module_completions cmc ON cmc.id = cr.subject_id
  LEFT JOIN external_completions ec ON ec.id = cr.subject_id
  LEFT JOIN external_credit_targets t ON t.id = ec.external_credit_target_id
  LEFT JOIN external_credit_target_codes code ON code.id = ec.external_credit_target_code_id
WHERE cr.id = ANY($1)
  AND s.is_withdrawn
        "#,
        credit_registration_ids,
        &CreditRegistrationState::SUCCESS_STATES as &[CreditRegistrationState],
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            use SubjectWithdrawalReason as Reason;
            // Most final first: a deleted completion explains the row even if mooc.fi also lost it.
            let reason = [
                (row.completion_deleted, Reason::CompletionDeleted),
                (row.target_deleted, Reason::TargetDeleted),
                (row.code_deleted, Reason::CodeDeleted),
                (row.missing_upstream, Reason::MissingUpstream),
                (row.registered_upstream, Reason::RegisteredUpstream),
                (row.registered_equivalent, Reason::RegisteredEquivalent),
                (
                    row.registered_under_our_organization,
                    Reason::RegisteredUnderOurOrganization,
                ),
                (row.not_taken_over, Reason::NotTakenOver),
                (row.tier_below_minimum, Reason::TierBelowMinimum),
            ]
            .into_iter()
            .find_map(|(holds, reason)| holds.then_some(reason));
            (
                row.id,
                SubjectWithdrawal {
                    reason,
                    registered_equivalent_credit_registration_id: row
                        .registered_equivalent_credit_registration_id,
                    is_cancellable: cancels_on_withdrawal(row.state),
                },
            )
        })
        .collect())
}
