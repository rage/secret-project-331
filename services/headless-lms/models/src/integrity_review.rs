/*!
Who may learn that a completion awaits integrity review.

A viewer never learns it of their own completions, so a student cannot tell they are under
suspicion, and learns it of other users' only with the integrity review permission. Every
response that carries review state is redacted here before it leaves the backend.
*/

use crate::course_instance_enrollments::CourseEnrollmentsInfo;
use crate::course_module_completions::{
    CourseModuleCompletion, CourseModuleCompletionWithRegistrationInfo,
};
use crate::credit_registrations::{CreditRegistrationState, StudentCreditRegistration};
use crate::library::credit_registration::enrolment_check_schedule::EnrolmentCheckSource;
use crate::library::progressing::CourseInstanceCompletionSummary;
use crate::library::students_view::CompletionGridRow;
use crate::prelude::*;
use crate::suspected_cheaters::SuspectedCheaters;

/// The viewer a response is redacted for.
#[derive(Debug, Clone, Copy)]
pub struct ReviewFlagViewer {
    viewer_id: Option<Uuid>,
    can_review_others: bool,
}

impl ReviewFlagViewer {
    /// `can_review_others`: whether the viewer holds the integrity review permission over the
    /// users in the response.
    pub fn new(viewer_id: impl Into<Option<Uuid>>, can_review_others: bool) -> Self {
        Self {
            viewer_id: viewer_id.into(),
            can_review_others,
        }
    }

    /// Whether the viewer may learn the review state of `owner_id`'s completions.
    pub fn sees_review_state_of(&self, owner_id: Uuid) -> bool {
        self.can_review_others && self.viewer_id != Some(owner_id)
    }

    /// `None` for an anonymous viewer.
    pub fn viewer_id(&self) -> Option<Uuid> {
        self.viewer_id
    }

    /// See [`Self::new`].
    pub fn can_review_others(&self) -> bool {
        self.can_review_others
    }

    fn is_own(&self, owner_id: Uuid) -> bool {
        self.viewer_id == Some(owner_id)
    }
}

/// A response that may carry review state the viewer must not see.
pub trait RedactReviewFlags {
    /// Whether a flagged row belongs to someone other than `viewer_id`. Only then does the
    /// viewer's permission matter, so callers look it up only when this holds.
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool;

    /// Hides the review state `viewer` may not see.
    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer);
}

/// A completion row that carries its owner and review flag.
trait FlaggedCompletion {
    fn owner_id(&self) -> Uuid;
    fn is_flagged(&self) -> bool;
    fn clear_flag(&mut self);
}

impl FlaggedCompletion for CourseModuleCompletion {
    fn owner_id(&self) -> Uuid {
        self.user_id
    }
    fn is_flagged(&self) -> bool {
        self.needs_to_be_reviewed
    }
    fn clear_flag(&mut self) {
        self.needs_to_be_reviewed = false;
    }
}

impl FlaggedCompletion for CourseModuleCompletionWithRegistrationInfo {
    fn owner_id(&self) -> Uuid {
        self.user_id
    }
    fn is_flagged(&self) -> bool {
        self.needs_to_be_reviewed
    }
    fn clear_flag(&mut self) {
        self.needs_to_be_reviewed = false;
    }
}

fn has_flagged_completions_of_others<'a, T: FlaggedCompletion + 'a>(
    completions: impl IntoIterator<Item = &'a T>,
    viewer_id: Uuid,
) -> bool {
    completions
        .into_iter()
        .any(|completion| completion.owner_id() != viewer_id && completion.is_flagged())
}

/// Drops the viewer's own flagged completions rather than unflagging them: one must look like a
/// completion that does not exist yet.
fn redact_completions<T: FlaggedCompletion>(completions: &mut Vec<T>, viewer: ReviewFlagViewer) {
    completions.retain_mut(|completion| {
        let owner_id = completion.owner_id();
        if viewer.is_own(owner_id) {
            return !completion.is_flagged();
        }
        if !viewer.sees_review_state_of(owner_id) {
            completion.clear_flag();
        }
        true
    });
}

impl RedactReviewFlags for Vec<CourseModuleCompletion> {
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool {
        has_flagged_completions_of_others(self, viewer_id)
    }

    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer) {
        redact_completions(self, viewer);
    }
}

impl RedactReviewFlags for CourseInstanceCompletionSummary {
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool {
        has_flagged_completions_of_others(
            self.users_with_course_module_completions
                .iter()
                .flat_map(|student| &student.completed_modules),
            viewer_id,
        )
    }

    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer) {
        for student in &mut self.users_with_course_module_completions {
            redact_completions(&mut student.completed_modules, viewer);
        }
    }
}

/// Not for the student's own views such as their studies page, which need the flagged completions
/// to pick the registration flow; see `select_registration_completion`.
impl RedactReviewFlags for CourseEnrollmentsInfo {
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool {
        has_flagged_completions_of_others(
            self.course_enrollments
                .iter()
                .flat_map(|enrollment| &enrollment.course_module_completions),
            viewer_id,
        )
    }

    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer) {
        for enrollment in &mut self.course_enrollments {
            redact_completions(&mut enrollment.course_module_completions, viewer);
            enrollment.course_module_completions_needing_review = enrollment
                .course_module_completions
                .iter()
                .filter(|completion| completion.needs_to_be_reviewed)
                .count() as i32;
        }
    }
}

/// The grid keeps a row for every student and module, so the viewer's own flagged row stays but
/// shows no result, as a module not completed yet does.
impl RedactReviewFlags for Vec<CompletionGridRow> {
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool {
        self.iter()
            .any(|row| row.user_id != viewer_id && row.needs_to_be_reviewed)
    }

    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer) {
        for row in self {
            if viewer.is_own(row.user_id) && row.needs_to_be_reviewed {
                row.grade = None;
                row.passed = None;
                row.registered = false;
            }
            if !viewer.sees_review_state_of(row.user_id) {
                row.needs_to_be_reviewed = false;
            }
        }
    }
}

impl RedactReviewFlags for Vec<SuspectedCheaters> {
    fn has_flags_of_others(&self, viewer_id: Uuid) -> bool {
        self.iter().any(|cheater| cheater.user_id != viewer_id)
    }

    fn redact_review_flags(&mut self, viewer: ReviewFlagViewer) {
        self.retain(|cheater| viewer.sees_review_state_of(cheater.user_id));
    }
}

/// The student's own credit registrations with their review state hidden: a row whose completion
/// awaits review shows as newly created, or not at all once a later row has superseded it.
pub(crate) fn redact_own_credit_registrations(
    registrations: Vec<StudentCreditRegistration>,
) -> Vec<StudentCreditRegistration> {
    registrations
        .into_iter()
        .filter_map(|registration| {
            if !registration.completion_awaits_review {
                Some(registration)
            } else if registration.superseded_by_id.is_none() {
                Some(as_newly_created_pending(registration))
            } else {
                None
            }
        })
        .collect()
}

/// The row as it stands when created for a completion that is not yet eligible: whatever the
/// pipeline did with it before the completion came under review must not show.
fn as_newly_created_pending(registration: StudentCreditRegistration) -> StudentCreditRegistration {
    StudentCreditRegistration {
        state: CreditRegistrationState::Pending,
        error_code: None,
        next_attempt_at: registration.created_at,
        registered_at: None,
        sisu_attainment_id: None,
        student_number: None,
        credits: None,
        grade_id: None,
        grade_scale_id: None,
        attempt_number: 1,
        superseded_by_id: None,
        superseded_at: None,
        enrolment_checked_at: None,
        enrolment_check_requested_at: None,
        no_usable_enrolment_since: None,
        enrolment_check_anchor_at: None,
        enrolment_check_source: EnrolmentCheckSource::Schedule,
        enrolment_resolved: false,
        enrolment_realisation_name: None,
        submitted_at: None,
        has_submitted_attainment: false,
        partially_registered_at: None,
        completion_eligible: false,
        ..registration
    }
}
