//! Which phases exist, which process runs each, and what each may be narrowed on.

use headless_lms_models::credit_registrations::CreditRegistrationState;
use headless_lms_models::credit_registrations::RegistrationScope;
use headless_lms_models::library::credit_registration::study_registry::RegistryOperation;
use headless_lms_models::suotar_circuit_breakers::BreakerTarget;

/// A pipeline phase. [`CreditRegistrationPhase::as_str`] is canonical: it is
/// `credit_registration_phase_state.phase`, the tick endpoint's `?phase=` and the audit log's
/// `target_phase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreditRegistrationPhase {
    Materialize,
    Preconditions,
    ResolveEnrolments,
    MoocfiRecheck,
    Import,
    Verify,
    LegacyMirror,
    MoocfiReport,
    StudentNotifications,
    EnrolmentDiscovery,
    LinkEmails,
    ConfigValidation,
    RetentionSweep,
    LedgerSnapshot,
    SisuCatalog,
}

/// The worker process that runs a phase's loop. The two are separate OS processes, each with its
/// own circuit breakers and limiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkerProcess {
    /// Owns the ledger.
    CreditRegistrar,
    /// Owns everything about credit registration except the ledger.
    SuotarSyncer,
}

impl WorkerProcess {
    pub const ALL: [Self; 2] = [Self::CreditRegistrar, Self::SuotarSyncer];

    /// `credit_registration_phase_state.process_name`, and the caller the audit log names.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CreditRegistrar => "credit-registrar",
            Self::SuotarSyncer => "suotar-syncer",
        }
    }
}

/// Everything fixed about one phase, declared in one place.
#[derive(Debug)]
pub struct PhaseSpec {
    /// See [`CreditRegistrationPhase::as_str`].
    pub name: &'static str,
    pub process: WorkerProcess,
    pub scope: ScopeSupport,
    /// What one iteration asks of the study registry, one after the other. Empty for a
    /// database-only phase, which no breaker ever holds back.
    /// `study_registry_endpoints` names them as Suotar endpoints.
    pub operations: &'static [RegistryOperation],
    /// The circuit breakers that pause the phase.
    pub breakers: &'static [BreakerTarget],
    /// The ledger states this phase is the one to move a row out of; see
    /// [`CreditRegistrationPhase::owned_states`].
    pub owned_states: &'static [CreditRegistrationState],
    /// The phase does nothing but account linking, and so is skipped while the deployment has
    /// linking switched off. `enrolment-discovery` is not one: with linking off it still wakes
    /// linked students' registrations and only leaves out the mails.
    pub is_account_linking_only: bool,
    /// Sends attainments, so sits out the nightly
    /// [`sisu_day_gap`](headless_lms_models::library::credit_registration::sisu_day_gap).
    pub waits_out_sisu_day_gap: bool,
    /// Calls mooc.fi, so is skipped while the deployment has delegated credit registration off.
    pub calls_moocfi: bool,
}

/// What a spec below leaves as it is: a `credit-registrar` phase over ledger rows that calls no
/// study registry.
const DEFAULTS: PhaseSpec = PhaseSpec {
    name: "",
    process: WorkerProcess::CreditRegistrar,
    scope: ScopeSupport::LEDGER,
    operations: &[],
    breakers: &[],
    owned_states: &[],
    is_account_linking_only: false,
    waits_out_sisu_day_gap: false,
    calls_moocfi: false,
};

const STUDY_REGISTRY: &[BreakerTarget] = &[BreakerTarget::StudyRegistry];

/// These reach their rows through the module or mooc.fi code, which has no user dimension: a
/// roster and a configuration are facts about a course, not about one of our accounts.
const CREDIT_UNITS: ScopeSupport = ScopeSupport {
    course: true,
    external_credit_target: true,
    user: false,
    registration_ids: false,
};

const MATERIALIZE: PhaseSpec = PhaseSpec {
    name: "materialize",
    // No ledger row exists yet, so there is no registration id to narrow on.
    scope: ScopeSupport {
        course: true,
        external_credit_target: true,
        user: true,
        registration_ids: false,
    },
    ..DEFAULTS
};
const PRECONDITIONS: PhaseSpec = PhaseSpec {
    name: "preconditions",
    owned_states: &[
        CreditRegistrationState::Pending,
        CreditRegistrationState::LikelyIgnoringLinkingEmails,
        CreditRegistrationState::FailedRetryable,
        CreditRegistrationState::Blocked,
    ],
    ..DEFAULTS
};
const RESOLVE_ENROLMENTS: PhaseSpec = PhaseSpec {
    name: "resolve-enrolments",
    // The person lookup for links that lack one, then the enrolment lookup.
    operations: &[
        RegistryOperation::ResolvePersons,
        RegistryOperation::ResolveEnrolments,
    ],
    breakers: STUDY_REGISTRY,
    owned_states: &[
        CreditRegistrationState::ReadyToSubmit,
        CreditRegistrationState::ResolvingEnrolment,
        CreditRegistrationState::NoUsableEnrolment,
    ],
    ..DEFAULTS
};
const MOOCFI_RECHECK: PhaseSpec = PhaseSpec {
    name: "moocfi-recheck",
    calls_moocfi: true,
    ..DEFAULTS
};
const IMPORT: PhaseSpec = PhaseSpec {
    name: "import",
    operations: &[RegistryOperation::ImportAttainments],
    // Sisu timing out on submissions says nothing about the rest of Suotar, so only this phase
    // stops for it.
    breakers: &[BreakerTarget::StudyRegistry, BreakerTarget::SisuSubmissions],
    owned_states: &[
        CreditRegistrationState::CheckingEnrolment,
        CreditRegistrationState::Submitting,
    ],
    waits_out_sisu_day_gap: true,
    ..DEFAULTS
};
const VERIFY: PhaseSpec = PhaseSpec {
    name: "verify",
    // The poll, then the recovery lookup for rows with nothing to poll by.
    operations: &[
        RegistryOperation::VerifyAttainments,
        RegistryOperation::ResolveEnrolments,
    ],
    breakers: STUDY_REGISTRY,
    owned_states: &[
        CreditRegistrationState::AwaitingVerification,
        CreditRegistrationState::PartiallyRegistered,
        CreditRegistrationState::SubmissionUncertain,
    ],
    ..DEFAULTS
};
const LEGACY_MIRROR: PhaseSpec = PhaseSpec {
    name: "legacy-mirror",
    ..DEFAULTS
};
const MOOCFI_REPORT: PhaseSpec = PhaseSpec {
    name: "moocfi-report",
    calls_moocfi: true,
    ..DEFAULTS
};
const STUDENT_NOTIFICATIONS: PhaseSpec = PhaseSpec {
    name: "student-notifications",
    ..DEFAULTS
};
const ENROLMENT_DISCOVERY: PhaseSpec = PhaseSpec {
    name: "enrolment-discovery",
    process: WorkerProcess::SuotarSyncer,
    scope: CREDIT_UNITS,
    operations: &[RegistryOperation::ListCourseRoster],
    breakers: STUDY_REGISTRY,
    ..DEFAULTS
};
const LINK_EMAILS: PhaseSpec = PhaseSpec {
    name: "link-emails",
    process: WorkerProcess::SuotarSyncer,
    scope: CREDIT_UNITS,
    is_account_linking_only: true,
    ..DEFAULTS
};
const CONFIG_VALIDATION: PhaseSpec = PhaseSpec {
    name: "config-validation",
    process: WorkerProcess::SuotarSyncer,
    scope: CREDIT_UNITS,
    operations: &[RegistryOperation::ValidateCourseCodes],
    breakers: STUDY_REGISTRY,
    ..DEFAULTS
};
const RETENTION_SWEEP: PhaseSpec = PhaseSpec {
    name: "retention-sweep",
    process: WorkerProcess::SuotarSyncer,
    // Sweeps whole tables by age; there is nothing in them to narrow on.
    scope: ScopeSupport::NONE,
    ..DEFAULTS
};
const LEDGER_SNAPSHOT: PhaseSpec = PhaseSpec {
    name: "ledger-snapshot",
    process: WorkerProcess::SuotarSyncer,
    // Counts every row in the ledger for the day; a scoped run would write that as if it were
    // everyone's snapshot.
    scope: ScopeSupport::NONE,
    ..DEFAULTS
};

const SISU_CATALOG: PhaseSpec = PhaseSpec {
    name: "sisu-catalog",
    process: WorkerProcess::SuotarSyncer,
    scope: CREDIT_UNITS,
    // Calls Sisu's public catalog, not Suotar, so no Suotar breaker or outage holds it back.
    ..DEFAULTS
};

impl CreditRegistrationPhase {
    /// Every phase, in pipeline order.
    pub const ALL: [Self; 15] = [
        Self::Materialize,
        Self::Preconditions,
        Self::ResolveEnrolments,
        Self::MoocfiRecheck,
        Self::Import,
        Self::Verify,
        Self::LegacyMirror,
        Self::MoocfiReport,
        Self::StudentNotifications,
        Self::EnrolmentDiscovery,
        Self::LinkEmails,
        Self::ConfigValidation,
        Self::RetentionSweep,
        Self::LedgerSnapshot,
        Self::SisuCatalog,
    ];

    /// Everything fixed about the phase.
    pub fn spec(self) -> &'static PhaseSpec {
        match self {
            Self::Materialize => &MATERIALIZE,
            Self::Preconditions => &PRECONDITIONS,
            Self::ResolveEnrolments => &RESOLVE_ENROLMENTS,
            Self::MoocfiRecheck => &MOOCFI_RECHECK,
            Self::Import => &IMPORT,
            Self::Verify => &VERIFY,
            Self::LegacyMirror => &LEGACY_MIRROR,
            Self::MoocfiReport => &MOOCFI_REPORT,
            Self::StudentNotifications => &STUDENT_NOTIFICATIONS,
            Self::EnrolmentDiscovery => &ENROLMENT_DISCOVERY,
            Self::LinkEmails => &LINK_EMAILS,
            Self::ConfigValidation => &CONFIG_VALIDATION,
            Self::RetentionSweep => &RETENTION_SWEEP,
            Self::LedgerSnapshot => &LEDGER_SNAPSHOT,
            Self::SisuCatalog => &SISU_CATALOG,
        }
    }

    /// The phase's canonical name; see [`CreditRegistrationPhase`].
    pub fn as_str(self) -> &'static str {
        self.spec().name
    }

    /// The phase [`Self::as_str`] names `name`, if any.
    pub fn from_phase_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|phase| phase.as_str() == name)
    }

    /// Where the phase sits in [`Self::ALL`]'s pipeline order, for sorting phases by it.
    pub fn pipeline_index(self) -> usize {
        Self::ALL
            .iter()
            .position(|phase| *phase == self)
            .unwrap_or(Self::ALL.len())
    }

    /// The ledger states this phase is the one to move a row out of.
    ///
    /// Empty for the phases whose work is not a ledger state at all: `materialize`'s queue is
    /// completions with no row yet, and the syncer's phases work on course modules. Narrower than
    /// what `preconditions` may claim, which is every non-terminal row: these are the states nothing
    /// else advances. How many of their rows are waiting on the phase is [`Self::queue_depth`].
    pub fn owned_states(self) -> &'static [CreditRegistrationState] {
        self.spec().owned_states
    }

    /// The live rows waiting on this phase: the Workers tab's "queue depth it is responsible for",
    /// and the depth the failing-phase alert asks about before calling a quiet phase wedged.
    ///
    /// `depth_of` is the live count of a state. `due_enrolment_checks` stands in for
    /// `no_usable_enrolment`, whose other rows wait for their schedule rather than for the phase.
    pub fn queue_depth(
        self,
        depth_of: impl Fn(CreditRegistrationState) -> i64,
        due_enrolment_checks: i64,
    ) -> i64 {
        self.owned_states()
            .iter()
            .map(|&state| {
                if state == CreditRegistrationState::NoUsableEnrolment {
                    due_enrolment_checks
                } else {
                    depth_of(state)
                }
            })
            .sum()
    }
}

/// Which of the scope's dimensions a phase's claim query can apply. Declared rather than assumed,
/// so a phase added later cannot quietly ignore a scope and sweep the whole database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeSupport {
    pub course: bool,
    pub external_credit_target: bool,
    pub user: bool,
    pub registration_ids: bool,
}

impl ScopeSupport {
    pub const NONE: Self = Self {
        course: false,
        external_credit_target: false,
        user: false,
        registration_ids: false,
    };
    /// The phases that claim ledger rows, which carry every key themselves.
    pub const LEDGER: Self = Self {
        course: true,
        external_credit_target: true,
        user: true,
        registration_ids: true,
    };

    pub(crate) fn covers(self, scope: &RegistrationScope) -> bool {
        let requested_unsupported = (scope.course_id.is_some() && !self.course)
            || (scope.external_credit_target_id.is_some() && !self.external_credit_target)
            || (scope.user_id.is_some() && !self.user)
            || (!scope.credit_registration_ids.is_empty() && !self.registration_ids);
        !requested_unsupported
    }
}

#[cfg(test)]
mod tests {
    use headless_lms_models::credit_registration_phase_state::PHASES;
    use uuid::Uuid;

    use super::*;

    /// A mismatch with the seeded `credit_registration_phase_state` rows makes a tick or a
    /// heartbeat silently target a row that does not exist.
    #[test]
    fn phase_names_match_the_seeded_rows() {
        let from_enum: Vec<&str> = CreditRegistrationPhase::ALL
            .iter()
            .map(|phase| phase.as_str())
            .collect();
        assert_eq!(from_enum, PHASES);
        assert_eq!(from_enum.len(), 15);
    }

    /// A phase that cannot honour the narrowing it was handed has to say so, or a caller that
    /// believes it narrowed the run gets a silently wrong answer.
    #[test]
    fn a_phase_refuses_a_scope_it_cannot_apply() {
        let ids = RegistrationScope {
            credit_registration_ids: vec![Uuid::new_v4()],
            ..RegistrationScope::default()
        };
        assert!(
            !CreditRegistrationPhase::Materialize
                .spec()
                .scope
                .covers(&ids)
        );
        assert!(CreditRegistrationPhase::Import.spec().scope.covers(&ids));
        assert!(
            !CreditRegistrationPhase::RetentionSweep
                .spec()
                .scope
                .covers(&RegistrationScope::for_course(Uuid::new_v4()))
        );
    }
}
