//! The proof of work every stored answer needs: graded submits, pastes and backups, from the
//! browser and from native clients, and the uploads they name.
//!
//! A client fetches a challenge bound to the user and the exercise from [`AnswerProofs::issue`],
//! solves it, and sends the solution in [`ANSWER_PROOF_HEADER`]. A route storing an answer takes an
//! [`AnswerGate`], which checks the solution and the route's [`HardLimit`] before the answer's
//! transaction. The answer spends the challenge with [`VerifiedProof::spend`] inside the
//! transaction once the cheap checks have passed, and [`VerifiedProof::finish`] counts it after the
//! commit. Spent challenges live in Postgres; the counts that set the difficulty live in Redis, per
//! user and exercise service and globally per service, see [`difficulty`].
//!
//! An upload names a solved challenge too, and stays unusable until a stored answer spends that
//! challenge: the answer that spends it, or any later one once it has been spent or has expired.

pub mod difficulty;

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use actix_web::FromRequest;
use chrono::SubsecRound;
use exercise_services_api::{ANSWER_PROOF_HEADER, AnswerChallenge, AnswerChallengeKind};
use headless_lms_models::altcha_spent_challenges;
use headless_lms_models::errors::MessageKey;
use headless_lms_utils::cache::Cache;
use secrecy::{ExposeSecret, SecretString};
use std::future::{Ready, ready};

use self::difficulty::{
    Conditions, Refusal, Requirement, SURGE_WINDOW, ServiceLoad, ServicePolicy, WINDOWS, WindowRule,
};
use crate::domain::proof_of_work;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::domain::redis_windows::{self, Limit, Shape, Window};
use crate::prelude::*;

/// Shorter than the account forms' ten minutes: a client solves right before it sends.
pub const CHALLENGE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Challenges one user may fetch, across exercises.
const ISSUE_LIMIT: HardLimit = HardLimit {
    name: "answer_challenges",
    windows: &[(Duration::from_secs(60), 120)],
};
/// Coarse buckets suffice for the day window and keep a heavy user's Redis memory fixed.
const DAY_WINDOW_BUCKET: Duration = Duration::from_secs(15 * 60);
/// How long the free answer a server-side failure grants waits to be fetched.
const FREE_ANSWER_LIFETIME: Duration = Duration::from_secs(15 * 60);
const KEY_PREFIX: &str = "answers";
const RATE_LIMITED_MESSAGE: &str = "Too many requests; try again later.";

/// The 422 causes an answer-storing route's OpenAPI description lists for its proof.
pub const PROOF_REFUSED_422: &str = "the challenge solution is missing (`answer_proof_missing`) or not accepted (`answer_proof_invalid`)";

/// Why an answer-storing or challenge route answers 429 past the user's answer budget, for its
/// OpenAPI description.
pub const ANSWERS_REFUSED_429: &str = "the user has sent too many answers recently or is locked out for a while (`rate_limited`, with `Retry-After`)";

/// An answer-storing route's OpenAPI description of its 409, e.g. `("pasting", "paste")`.
pub fn stale_proof_409(doing: &str, verb: &str) -> String {
    format!(
        "The challenge was issued at a lower difficulty than {doing} now takes (`answer_proof_stale`); fetch a new one and {verb} again"
    )
}

/// A per-user cap on a costly request, enforced by a route's [`AnswerGate`].
#[derive(Debug)]
pub struct HardLimit {
    pub name: &'static str,
    /// Each a window length and the most requests it allows.
    pub windows: &'static [(Duration, u64)],
}

/// The operator's switches, from the environment.
#[derive(Debug, Clone, Default)]
pub struct AnswerProofSettings {
    /// The kill switch: every slowdown factor becomes 1, leaving the base times the service cost.
    pub is_ramping_disabled: bool,
    /// By exercise service slug.
    pub service_overrides: HashMap<String, ServicePolicyOverride>,
}

/// Replaces parts of one exercise service's [`ServicePolicy`].
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ServicePolicyOverride {
    pub submission_cost: Option<f64>,
    pub work_cap_factor: Option<f64>,
    pub max_unspent_challenges: Option<u64>,
    pub surge_threshold_per_minute: Option<u64>,
    #[serde(default)]
    pub answer_windows: BTreeMap<WindowName, WindowRuleOverride>,
}

impl ServicePolicyOverride {
    /// Why the override cannot apply, if it cannot.
    pub fn validate(&self) -> Result<(), String> {
        let cost_range = models::exercise_service_info::SUBMISSION_COST_RANGE;
        if let Some(cost) = self.submission_cost
            && !cost_range.contains(&cost)
        {
            return Err(format!(
                "submission_cost is {cost}, outside {}-{}",
                cost_range.start(),
                cost_range.end()
            ));
        }
        if let Some(cap) = self.work_cap_factor
            && !(cap >= 1.0 && cap.is_finite())
        {
            return Err(format!("work_cap_factor is {cap}, below 1"));
        }
        for (name, rule) in &self.answer_windows {
            if !WindowRule::from(*rule).is_valid() {
                return Err(format!(
                    "answer_windows.{name:?} needs free < full <= refuse_at"
                ));
            }
        }
        Ok(())
    }
}

/// One of [`difficulty::WINDOWS`], as an override names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum WindowName {
    #[serde(rename = "1m")]
    Minute,
    #[serde(rename = "15m")]
    FifteenMinutes,
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "24h")]
    Day,
}

impl WindowName {
    /// The window's position in [`difficulty::WINDOWS`].
    fn index(self) -> usize {
        match self {
            Self::Minute => 0,
            Self::FifteenMinutes => 1,
            Self::Hour => 2,
            Self::Day => 3,
        }
    }
}

/// A whole [`WindowRule`], as an override gives it.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WindowRuleOverride {
    pub free: u64,
    pub full: u64,
    pub refuse_at: u64,
    pub lock_seconds: u64,
}

impl From<WindowRuleOverride> for WindowRule {
    fn from(rule: WindowRuleOverride) -> Self {
        WindowRule::new(rule.free, rule.full, rule.refuse_at, rule.lock_seconds)
    }
}

/// Issues, verifies and counts answer proofs. One per server, as app data.
pub struct AnswerProofs {
    secret: SecretString,
    cache: Cache,
    settings: AnswerProofSettings,
    test_mode: bool,
    /// Per-process stand-ins for the [`HardLimit`]s while Redis cannot count, keyed by name.
    fallback_limits: Mutex<HashMap<&'static str, Arc<EndpointLimiters>>>,
}

/// What the challenge's signed data carries, besides the expiry. Integers only: a client re-encodes
/// the challenge, and a float could come back spelled differently and break the signature. No
/// `purpose`, so the account forms reject it; a form's challenge lacks `kind`, so it never parses
/// as one.
#[derive(Debug, Serialize, Deserialize)]
struct SignedTerms {
    kind: AnswerChallengeKind,
    challenge_id: Uuid,
    user_id: Uuid,
    exercise_id: Uuid,
    work: u32,
    is_free: bool,
}

/// A solved challenge whose signature and solution check out, from [`AnswerProofs::open`].
#[derive(Debug)]
struct OpenedProof {
    signature: String,
    terms: SignedTerms,
    expires_at: DateTime<Utc>,
    /// As the client reported it.
    solve_ms: Option<f64>,
}

/// An exercise service an answer to an exercise goes to, from [`AnswerProofs::answered_services`].
#[derive(Debug, Clone)]
pub struct AnsweredService {
    slug: String,
    policy: ServicePolicy,
}

/// The answer a proof must have been issued for.
#[derive(Debug, Clone, Copy)]
pub struct ProofTarget {
    pub user_id: Uuid,
    pub exercise_id: Uuid,
    pub is_exam: bool,
    pub kind: AnswerChallengeKind,
}

/// Why an answer's proof was refused: 409 when stale, 422 otherwise.
#[derive(Debug, Clone, Copy)]
enum ProofRefusal {
    Missing,
    Invalid,
    Stale,
    UploadAwaitsProof,
}

impl From<ProofRefusal> for ControllerError {
    fn from(refusal: ProofRefusal) -> Self {
        let (error_type, key, message) = match refusal {
            ProofRefusal::Missing => (
                ControllerErrorType::BadRequest,
                MessageKey::AnswerProofMissing,
                format!(
                    "Storing an answer needs a solved challenge in the {ANSWER_PROOF_HEADER} header."
                ),
            ),
            ProofRefusal::Invalid => (
                ControllerErrorType::BadRequest,
                MessageKey::AnswerProofInvalid,
                "The answer's challenge solution was not accepted. Fetch a new challenge.".to_string(),
            ),
            ProofRefusal::Stale => (
                ControllerErrorType::Conflict,
                MessageKey::AnswerProofStale,
                "Sending answers takes more work than when the challenge was issued. Fetch a new challenge and send the answer again.".to_string(),
            ),
            ProofRefusal::UploadAwaitsProof => (
                ControllerErrorType::BadRequest,
                MessageKey::UploadAwaitsAnswerProof,
                "The answer names an upload whose challenge has not been spent. Upload the files again with this answer's challenge.".to_string(),
            ),
        };
        ControllerError::new(error_type, message, None).with_message_key(key)
    }
}

fn kind_name(kind: AnswerChallengeKind) -> &'static str {
    match kind {
        AnswerChallengeKind::Answer => "answers",
        AnswerChallengeKind::Backup => "backups",
    }
}

fn count_key(user_id: Uuid, kind: AnswerChallengeKind, slug: &str, length: Duration) -> String {
    format!(
        "{KEY_PREFIX}:{user_id}:{}:{slug}:{}",
        kind_name(kind),
        length.as_secs()
    )
}

fn outstanding_key(user_id: Uuid, kind: AnswerChallengeKind, slug: &str) -> String {
    format!(
        "{KEY_PREFIX}:{user_id}:outstanding:{}:{slug}",
        kind_name(kind)
    )
}

fn lock_key(user_id: Uuid, slug: &str) -> String {
    format!("{KEY_PREFIX}:{user_id}:lock:{slug}")
}

fn free_answer_key(user_id: Uuid, exercise_id: Uuid) -> String {
    format!("{KEY_PREFIX}:{user_id}:free:{exercise_id}")
}

fn limit_key(user_id: Uuid, name: &str, length: Duration) -> String {
    format!("{KEY_PREFIX}:{user_id}:limit:{name}:{}", length.as_secs())
}

fn surge_key(slug: &str) -> String {
    format!("{KEY_PREFIX}:surge:{slug}")
}

/// How many windows [`counted_windows`] gives per service for `kind`.
fn windows_per_service(kind: AnswerChallengeKind) -> usize {
    match kind {
        AnswerChallengeKind::Answer => WINDOWS.len() + 1,
        AnswerChallengeKind::Backup => WINDOWS.len(),
    }
}

/// The user's windows of `kind` for one service, in the order of [`WINDOWS`].
fn user_windows(user_id: Uuid, kind: AnswerChallengeKind, slug: &str) -> [Window; 4] {
    WINDOWS.map(|length| Window {
        key: count_key(user_id, kind, slug, length),
        length,
        shape: if length == WINDOWS[WINDOWS.len() - 1] {
            Shape::Bucketed(DAY_WINDOW_BUCKET)
        } else {
            Shape::Sliding
        },
    })
}

/// The windows an answer of `kind` to the services counts in: per service, the user's windows, and
/// for an answer the surge window after them. [`AnswerProofs::conditions`] reads the counts back in
/// this order.
fn counted_windows<'a>(
    user_id: Uuid,
    slugs: impl IntoIterator<Item = &'a str>,
    kind: AnswerChallengeKind,
) -> Vec<Window> {
    slugs
        .into_iter()
        .flat_map(|slug| {
            let surge = (kind == AnswerChallengeKind::Answer).then(|| Window {
                key: surge_key(slug),
                length: SURGE_WINDOW,
                shape: Shape::Bucketed(Duration::from_secs(10)),
            });
            user_windows(user_id, kind, slug).into_iter().chain(surge)
        })
        .collect()
}

/// The policy a service gets before overrides: quizzes are answered many to a page, tmc answers
/// are costly to grade and come from desktops only.
fn default_policy(slug: &str, declared_cost: f64) -> ServicePolicy {
    let rules = |minute: (u64, u64, u64),
                 quarter: (u64, u64, u64),
                 hour: (u64, u64, u64),
                 day: (u64, u64, u64)| {
        [
            WindowRule::new(minute.0, minute.1, minute.2, 5 * 60),
            WindowRule::new(quarter.0, quarter.1, quarter.2, 30 * 60),
            WindowRule::new(hour.0, hour.1, hour.2, 2 * 60 * 60),
            WindowRule::new(day.0, day.1, day.2, 0),
        ]
    };
    let (cap, windows, surge_threshold_per_minute, max_unspent_challenges) = match slug {
        "quizzes" => (
            8192.0,
            rules(
                (30, 50, 100),
                (120, 200, 400),
                (300, 500, 1000),
                (1500, 3000, 6000),
            ),
            3000,
            60,
        ),
        "tmc" => (
            4096.0,
            rules((2, 4, 8), (10, 18, 36), (30, 50, 100), (150, 250, 500)),
            300,
            3,
        ),
        _ => (
            2048.0,
            rules((4, 6, 12), (25, 35, 70), (60, 90, 180), (300, 450, 900)),
            600,
            8,
        ),
    };
    ServicePolicy {
        cost: declared_cost,
        cap,
        windows,
        surge_threshold_per_minute,
        max_unspent_challenges,
    }
}

/// `policy` with each setting `policy_override` names replaced.
fn apply_override(
    mut policy: ServicePolicy,
    policy_override: &ServicePolicyOverride,
) -> ServicePolicy {
    if let Some(cost) = policy_override.submission_cost {
        policy.cost = cost;
    }
    if let Some(cap) = policy_override.work_cap_factor {
        policy.cap = cap;
    }
    if let Some(max) = policy_override.max_unspent_challenges {
        policy.max_unspent_challenges = max;
    }
    if let Some(threshold) = policy_override.surge_threshold_per_minute {
        policy.surge_threshold_per_minute = threshold;
    }
    for (name, rule) in &policy_override.answer_windows {
        policy.windows[name.index()] = (*rule).into();
    }
    policy
}

impl AnswerProofs {
    /// `secret` signs the challenges; `test_mode` accepts answers without a proof, which the
    /// plain-HTTP development host needs because browsers refuse to solve there.
    pub fn new(
        secret: SecretString,
        cache: Cache,
        settings: AnswerProofSettings,
        test_mode: bool,
    ) -> Self {
        Self {
            secret,
            cache,
            settings,
            test_mode,
            fallback_limits: Default::default(),
        }
    }

    fn base_work(&self) -> f64 {
        if self.test_mode {
            difficulty::TEST_MODE_BASE_WORK
        } else {
            difficulty::BASE_WORK
        }
    }

    fn cost(&self) -> u32 {
        if self.test_mode {
            difficulty::TEST_MODE_COST
        } else {
            difficulty::COST
        }
    }

    /// The exercise services an answer to the exercise goes to, for [`Self::issue`].
    pub async fn answered_services(
        &self,
        conn: &mut PgConnection,
        exercise_id: Uuid,
    ) -> ModelResult<Vec<AnsweredService>> {
        let costs =
            models::exercise_service_info::get_submission_costs_for_exercise(conn, exercise_id)
                .await?;
        Ok(costs
            .into_iter()
            .map(|(slug, cost)| {
                let policy = default_policy(&slug, cost);
                let policy = match self.settings.service_overrides.get(&slug) {
                    Some(policy_override) => apply_override(policy, policy_override),
                    None => policy,
                };
                AnsweredService { slug, policy }
            })
            .collect())
    }

    /// The policy an answer of `kind` to `service` is judged by.
    fn policy_for(service: &AnsweredService, kind: AnswerChallengeKind) -> ServicePolicy {
        match kind {
            AnswerChallengeKind::Answer => service.policy.clone(),
            AnswerChallengeKind::Backup => difficulty::backup_policy(),
        }
    }

    /// What the work depends on now: [`Conditions::Free`] if `free_answer_key` names a set flag,
    /// which this clears, and [`Conditions::Uncounted`] when Redis cannot say.
    async fn conditions(
        &self,
        user_id: Uuid,
        services: &[AnsweredService],
        kind: AnswerChallengeKind,
        free_answer_key: Option<&str>,
    ) -> Conditions {
        let windows = counted_windows(
            user_id,
            services.iter().map(|service| service.slug.as_str()),
            kind,
        );
        let lock_keys: Vec<String> = match kind {
            AnswerChallengeKind::Answer => services
                .iter()
                .map(|service| lock_key(user_id, &service.slug))
                .collect(),
            AnswerChallengeKind::Backup => Vec::new(),
        };
        let reading = match redis_windows::read(&self.cache, &windows, &lock_keys, free_answer_key)
            .await
        {
            Ok(reading) if reading.was_flag_set => return Conditions::Free,
            Ok(reading) => reading,
            Err(error) => {
                warn!(
                    "Cannot count answers in Redis; issuing answer challenges at the raised fixed difficulty: {error}"
                );
                let (cost, cap) = difficulty::costliest(services.iter().map(|service| {
                    let policy = Self::policy_for(service, kind);
                    (policy.cost, policy.cap)
                }));
                return Conditions::Uncounted { cost, cap };
            }
        };
        let loads = services
            .iter()
            .zip(reading.counts.chunks(windows_per_service(kind)))
            .enumerate()
            .map(|(index, (service, counts))| ServiceLoad {
                policy: Self::policy_for(service, kind),
                counts: [counts[0], counts[1], counts[2], counts[3]],
                lock_left: reading.expiries.get(index).copied().flatten(),
                surge_count: counts.get(WINDOWS.len()).copied().unwrap_or(0),
            })
            .collect();
        Conditions::Counted(loads)
    }

    /// [`difficulty::requirement`] with this host's base work and kill switch.
    fn requirement(&self, conditions: &Conditions, is_exam: bool) -> Result<Requirement, Refusal> {
        difficulty::requirement(
            self.base_work(),
            conditions,
            is_exam,
            self.settings.is_ramping_disabled,
        )
    }

    /// The 429 for an answer of `kind` refused by `refusal`, telling when to try again: once the
    /// lock ends and every full window has room.
    async fn refused(
        &self,
        user_id: Uuid,
        services: &[AnsweredService],
        kind: AnswerChallengeKind,
        refusal: &Refusal,
    ) -> ControllerError {
        let window_waits = refusal
            .full_windows
            .iter()
            .filter_map(|&(service, window)| {
                let service = services.get(service)?;
                let rule = Self::policy_for(service, kind).windows[window];
                let counted = user_windows(user_id, kind, &service.slug)[window].clone();
                Some(async move {
                    redis_windows::time_until_below(&self.cache, &counted, rule.refuse_at)
                        .await
                        .unwrap_or_else(|error| {
                            warn!("Cannot tell when a full answer window frees: {error}");
                            counted.length
                        })
                })
            });
        let wait = futures::future::join_all(window_waits)
            .await
            .into_iter()
            .fold(refusal.lock_left, Duration::max);
        info!(
            target: "answer_proof",
            event = "refused",
            %user_id,
            ?kind,
            wait_seconds = wait.as_secs(),
            "Refused an answer past its budget"
        );
        ControllerError::too_many_requests(
            wait,
            "You have sent a lot of answers recently. Wait a while before sending more.",
        )
    }

    /// A fresh challenge for the user's next answer of `kind` to the exercise, whose `services`
    /// come from [`Self::answered_services`]. Refused with 429 when the user fetches challenges too
    /// fast or holds too many unspent ones for a service.
    pub async fn issue(
        &self,
        user_id: Uuid,
        exercise: &models::exercises::Exercise,
        kind: AnswerChallengeKind,
        services: &[AnsweredService],
    ) -> Result<AnswerChallenge, ControllerError> {
        let challenge_id = Uuid::new_v4();
        self.admit_issue(user_id, services, kind, challenge_id)
            .await?;
        let free_answer_key =
            (kind == AnswerChallengeKind::Answer).then(|| free_answer_key(user_id, exercise.id));
        let conditions = self
            .conditions(user_id, services, kind, free_answer_key.as_deref())
            .await;
        let requirement = match self.requirement(&conditions, exercise.exam_id.is_some()) {
            Ok(requirement) => requirement,
            Err(refusal) => {
                let outstanding: Vec<String> = services
                    .iter()
                    .map(|service| outstanding_key(user_id, kind, &service.slug))
                    .collect();
                if let Err(error) =
                    redis_windows::remove(&self.cache, &outstanding, &challenge_id.to_string())
                        .await
                {
                    warn!("Cannot release a refused answer challenge in Redis: {error}");
                }
                return Err(self.refused(user_id, services, kind, &refusal).await);
            }
        };
        let terms = SignedTerms {
            kind,
            challenge_id,
            user_id,
            exercise_id: exercise.id,
            work: requirement.work,
            is_free: matches!(conditions, Conditions::Free),
        };
        let challenge = self.sign(&terms, &requirement).await?;
        info!(
            target: "answer_proof",
            event = "issued",
            %user_id,
            exercise_id = %exercise.id,
            ?kind,
            work = requirement.work,
            user_factor = requirement.user_factor,
            surge_factor = requirement.surge_factor,
            slowdown = ?requirement.slowdown,
            reason = ?requirement.reason,
            is_counted = matches!(conditions, Conditions::Counted(_)),
            "Issued an answer challenge"
        );
        if requirement.slowdown == exercise_services_api::Slowdown::Strong {
            warn!(
                target: "answer_proof",
                %user_id,
                exercise_id = %exercise.id,
                user_factor = requirement.user_factor,
                surge_factor = requirement.surge_factor,
                "Answer challenge past the strong slowdown"
            );
        }
        Ok(challenge)
    }

    /// Counts the challenge `challenge_id` against [`ISSUE_LIMIT`] and the user's unspent ones per
    /// service, or refuses it with 429. Only [`ISSUE_LIMIT`] holds, per process, while Redis cannot
    /// count.
    async fn admit_issue(
        &self,
        user_id: Uuid,
        services: &[AnsweredService],
        kind: AnswerChallengeKind,
        challenge_id: Uuid,
    ) -> Result<(), ControllerError> {
        let mut limits = hard_limit_windows(&ISSUE_LIMIT, user_id);
        limits.extend(services.iter().map(|service| Limit {
            key: outstanding_key(user_id, kind, &service.slug),
            length: CHALLENGE_LIFETIME,
            max: Self::policy_for(service, kind).max_unspent_challenges,
        }));
        match redis_windows::admit(&self.cache, &limits, &challenge_id.to_string()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(refusal)) => Err(ControllerError::too_many_requests(
                refusal.retry_after,
                "Too many answer challenges requested; send the answers you have challenges for, or wait.",
            )),
            Err(error) => {
                warn!(
                    "Cannot limit answer challenge issuance in Redis, limiting it per process: {error}"
                );
                self.enforce_in_process(&ISSUE_LIMIT, user_id)
            }
        }
    }

    /// Signs `terms` into a challenge demanding `requirement`'s work, expiring after
    /// [`CHALLENGE_LIFETIME`].
    async fn sign(
        &self,
        terms: &SignedTerms,
        requirement: &Requirement,
    ) -> Result<AnswerChallenge, ControllerError> {
        let issued_at = Utc::now();
        // The signature covers whole seconds, so the advertised expiry must too.
        let expires_at = (issued_at
            + chrono::Duration::from_std(CHALLENGE_LIFETIME).unwrap_or(chrono::Duration::zero()))
        .trunc_subsecs(0);
        let data: BTreeMap<String, serde_json::Value> =
            match serde_json::to_value(terms).map_err(anyhow::Error::from)? {
                serde_json::Value::Object(map) => map.into_iter().collect(),
                _ => BTreeMap::new(),
            };
        let secret = self.secret.expose_secret().to_string();
        let cost = self.cost();
        let counter = rand::rng().random_range(difficulty::counter_range(requirement.work));
        let challenge = web::block(move || {
            proof_of_work::sign_challenge(&secret, cost, counter, data, expires_at)
        })
        .await
        .map_err(anyhow::Error::from)??;
        Ok(AnswerChallenge {
            challenge: serde_json::to_value(challenge).map_err(anyhow::Error::from)?,
            expected_work: requirement.work,
            expires_at,
            expires_in_seconds: u32::try_from((expires_at - issued_at).num_seconds().max(0))
                .unwrap_or(u32::MAX),
            slowdown: requirement.slowdown,
            reason: requirement.reason,
        })
    }

    /// Checks `header` for `target`'s answer: signature, expiry, solution, user, exercise, kind,
    /// unspent, not stale, and that the named uploads await no other pending challenge. Spends
    /// nothing except a stale challenge, so the retry can name the uploads made with it. Errors with
    /// 422 `answer_proof_missing`, `answer_proof_invalid` or `upload_awaits_answer_proof`, or 409
    /// `answer_proof_stale`.
    async fn verify(
        &self,
        conn: &mut PgConnection,
        target: ProofTarget,
        header: Option<&str>,
        file_upload_ids: &[Uuid],
    ) -> Result<VerifiedProof, ControllerError> {
        // Here, outside the answer's transaction: a failed cleanup must not block storing an answer.
        if let Err(error) = proof_of_work::delete_expired_occasionally(conn).await {
            warn!("Cannot delete expired spent answer challenges: {error}");
        }
        let opened = self
            .open(conn, target.user_id, target.exercise_id, header)
            .await?;
        if opened
            .as_ref()
            .is_some_and(|opened| opened.terms.kind != target.kind)
        {
            return Err(ProofRefusal::Invalid.into());
        }
        let services = self.answered_services(conn, target.exercise_id).await?;
        let mut proof = VerifiedProof {
            opened,
            target,
            slugs: services
                .iter()
                .map(|service| service.slug.clone())
                .collect(),
            locks: Vec::new(),
            is_spent: Cell::new(false),
            cache: self.cache.clone(),
        };
        let Some(opened) = &proof.opened else {
            return Ok(proof);
        };
        let issued_work = opened.terms.work;
        if !opened.terms.is_free
            && let conditions @ Conditions::Counted(_) = self
                .conditions(target.user_id, &services, target.kind, None)
                .await
        {
            let now = match self.requirement(&conditions, target.is_exam) {
                Ok(now) => now,
                Err(refusal) => {
                    return Err(self
                        .refused(target.user_id, &services, target.kind, &refusal)
                        .await);
                }
            };
            if difficulty::is_stale(issued_work, now.work) {
                info!(
                    target: "answer_proof",
                    event = "stale",
                    user_id = %target.user_id,
                    exercise_id = %target.exercise_id,
                    issued_work,
                    work = now.work,
                    "Refused a stale answer challenge"
                );
                let mut tx = conn.begin().await?;
                proof.spend(&mut tx, &[]).await?;
                tx.commit().await?;
                proof.release_outstanding().await;
                return Err(ProofRefusal::Stale.into());
            }
            proof.locks = services
                .iter()
                .zip(&now.locks)
                .filter(|(_, lock)| !lock.is_zero())
                .map(|(service, lock)| (lock_key(target.user_id, &service.slug), *lock))
                .collect();
        }
        proof
            .verify_uploads_are_paid_for(conn, file_upload_ids)
            .await?;
        Ok(proof)
    }

    /// Checks `header` on an upload for the exercise and returns the challenge to bind the uploads
    /// to, or `None` for an upload without a proof in test mode. Accepts either kind, and does not
    /// check staleness: the answer naming the uploads does.
    async fn verify_for_upload(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise_id: Uuid,
        header: Option<&str>,
    ) -> Result<Option<UploadProof>, ControllerError> {
        Ok(self
            .open(conn, user_id, exercise_id, header)
            .await?
            .map(|opened| UploadProof {
                digest: altcha_spent_challenges::signature_digest(&opened.signature),
                expires_at: opened.expires_at,
            }))
    }

    /// The solved challenge in `header`, checked for its signature, expiry, solution, user and
    /// exercise and for being unspent; `None` for a request without one in test mode.
    async fn open(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise_id: Uuid,
        header: Option<&str>,
    ) -> Result<Option<OpenedProof>, ControllerError> {
        let Some(payload) = header.filter(|header| !header.is_empty()) else {
            if self.test_mode {
                return Ok(None);
            }
            return Err(ProofRefusal::Missing.into());
        };
        let opened = self.decode(payload)?;
        if opened.terms.user_id != user_id || opened.terms.exercise_id != exercise_id {
            return Err(ProofRefusal::Invalid.into());
        }
        if altcha_spent_challenges::is_spent(conn, &opened.signature).await? {
            return Err(ProofRefusal::Invalid.into());
        }
        Ok(Some(opened))
    }

    /// The challenge `payload` solves, if the solution is right and the host signed the challenge.
    fn decode(&self, payload: &str) -> Result<OpenedProof, ProofRefusal> {
        let (challenge, solution) =
            proof_of_work::decode_and_verify(payload, self.secret.expose_secret())
                .ok_or(ProofRefusal::Invalid)?;
        let signature = challenge.signature.clone().ok_or(ProofRefusal::Invalid)?;
        let data = challenge
            .parameters
            .data
            .clone()
            .ok_or(ProofRefusal::Invalid)?;
        let terms: SignedTerms =
            serde_json::from_value(serde_json::Value::Object(data.into_iter().collect()))
                .map_err(|_| ProofRefusal::Invalid)?;
        let expires_at = challenge
            .parameters
            .expires_at
            .and_then(|timestamp| DateTime::from_timestamp(timestamp, 0))
            .ok_or(ProofRefusal::Invalid)?;
        Ok(OpenedProof {
            signature,
            terms,
            expires_at,
            solve_ms: solution.time,
        })
    }

    /// Refuses a request past `limit` for the user with 429 `rate_limited`, counting in this
    /// process alone while Redis cannot count.
    async fn enforce_limit(&self, limit: &HardLimit, user_id: Uuid) -> Result<(), ControllerError> {
        let windows = hard_limit_windows(limit, user_id);
        match redis_windows::admit(&self.cache, &windows, &Uuid::new_v4().to_string()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(refusal)) => Err(ControllerError::too_many_requests(
                refusal.retry_after,
                RATE_LIMITED_MESSAGE,
            )),
            Err(error) => {
                warn!(
                    "Cannot enforce the {} limit in Redis, enforcing it per process: {error}",
                    limit.name
                );
                self.enforce_in_process(limit, user_id)
            }
        }
    }

    /// Applies `limit` in this process alone, for when Redis cannot be reached.
    fn enforce_in_process(&self, limit: &HardLimit, user_id: Uuid) -> Result<(), ControllerError> {
        self.fallback_limiters(limit)
            .check_key(user_id.to_string())
            .map_err(|retry_after| {
                ControllerError::too_many_requests(retry_after, RATE_LIMITED_MESSAGE)
            })
    }

    /// The per-process limiters for `limit`, created on first use.
    fn fallback_limiters(&self, limit: &HardLimit) -> Arc<EndpointLimiters> {
        let mut limiters = self
            .fallback_limits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        limiters
            .entry(limit.name)
            .or_insert_with(|| Arc::new(EndpointLimiters::from_config(&fallback_config(limit))))
            .clone()
    }
}

/// `limit`'s windows as per-process quotas. Only the window lengths a quota has are supported.
fn fallback_config(limit: &HardLimit) -> RateLimitConfig {
    let mut config = RateLimitConfig::default();
    for (length, max) in limit.windows {
        let quota = match length.as_secs() {
            1 => &mut config.per_second,
            60 => &mut config.per_minute,
            3600 => &mut config.per_hour,
            86_400 => &mut config.per_day,
            _ => {
                error!(
                    "The {} limit has a window of {length:?}, which no quota has",
                    limit.name
                );
                continue;
            }
        };
        *quota = Some(*max);
    }
    config
}

/// `limit`'s windows as the user's Redis limits.
fn hard_limit_windows(limit: &HardLimit, user_id: Uuid) -> Vec<Limit> {
    limit
        .windows
        .iter()
        .map(|(length, max)| Limit {
            key: limit_key(user_id, limit.name, *length),
            length: *length,
            max: *max,
        })
        .collect()
}

/// Names the [`HardLimit`] a route's [`AnswerGate`] enforces.
pub trait GateLimit {
    const LIMIT: Option<&'static HardLimit>;
}

/// For a route whose answers need a proof but have no hard limit.
pub struct Unlimited;

impl GateLimit for Unlimited {
    const LIMIT: Option<&'static HardLimit> = None;
}

/// What a request storing an answer or its files must pass: the solved challenge it carries in
/// [`ANSWER_PROOF_HEADER`], and its route's [`HardLimit`]. Handlers extract it as [`AnswerGate`].
pub struct ProofGate {
    proofs: web::Data<AnswerProofs>,
    header: Option<String>,
    limit: Option<&'static HardLimit>,
}

impl ProofGate {
    /// Enforces the route's limit, then checks the proof for `target`'s answer naming
    /// `file_upload_ids`. 429 past the limit; see [`AnswerProofs::verify`] for the proof's errors.
    pub async fn verify(
        &self,
        conn: &mut PgConnection,
        target: ProofTarget,
        file_upload_ids: &[Uuid],
    ) -> Result<VerifiedProof, ControllerError> {
        self.enforce_limit(target.user_id).await?;
        self.proofs
            .verify(conn, target, self.header.as_deref(), file_upload_ids)
            .await
    }

    /// Checks the proof an upload for the exercise carries, then enforces the route's limit.
    /// Returns the challenge to bind the uploads to, or `None` without a proof in test mode; see
    /// [`AnswerProofs::verify_for_upload`].
    pub async fn verify_upload(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise_id: Uuid,
    ) -> Result<Option<UploadProof>, ControllerError> {
        let proof = self
            .proofs
            .verify_for_upload(conn, user_id, exercise_id, self.header.as_deref())
            .await?;
        self.enforce_limit(user_id).await?;
        Ok(proof)
    }

    /// Applies the route's [`HardLimit`], if it has one.
    async fn enforce_limit(&self, user_id: Uuid) -> Result<(), ControllerError> {
        match self.limit {
            Some(limit) => self.proofs.enforce_limit(limit, user_id).await,
            None => Ok(()),
        }
    }
}

/// Extracts the [`ProofGate`] of a route limited by `L`.
pub struct AnswerGate<L: GateLimit = Unlimited> {
    gate: ProofGate,
    _limit: PhantomData<L>,
}

impl<L: GateLimit> Deref for AnswerGate<L> {
    type Target = ProofGate;

    fn deref(&self) -> &ProofGate {
        &self.gate
    }
}

impl<L: GateLimit> FromRequest for AnswerGate<L> {
    type Error = ControllerError;
    type Future = Ready<Result<Self, ControllerError>>;

    fn from_request(req: &HttpRequest, _payload: &mut actix_http::Payload) -> Self::Future {
        let Some(proofs) = req.app_data::<web::Data<AnswerProofs>>().cloned() else {
            return ready(Err(controller_err!(
                InternalServerError,
                "Answer proofs are not configured".to_string()
            )));
        };
        let header = req
            .headers()
            .get(ANSWER_PROOF_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        ready(Ok(Self {
            gate: ProofGate {
                proofs,
                header,
                limit: L::LIMIT,
            },
            _limit: PhantomData,
        }))
    }
}

/// A solved challenge an upload sent, from [`ProofGate::verify_upload`].
#[derive(Debug)]
pub struct UploadProof {
    digest: Vec<u8>,
    expires_at: DateTime<Utc>,
}

impl UploadProof {
    /// Binds freshly stored uploads to the challenge, in the transaction that records them: only
    /// the answer that spends it may name them until it is spent or has expired.
    pub async fn bind(&self, conn: &mut PgConnection, file_upload_ids: &[Uuid]) -> ModelResult<()> {
        models::exercise_answer_uploads::await_answer_proof(
            conn,
            file_upload_ids,
            &self.digest,
            self.expires_at,
        )
        .await
    }
}

/// How storing the answer a [`VerifiedProof`] was for ended, for [`VerifiedProof::finish`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerOutcome {
    /// Its transaction committed.
    Stored,
    /// It failed, and its transaction was committed anyway to keep a record of the failure.
    /// `is_server_side` when the answer cannot have caused the failure.
    Failed { is_server_side: bool },
}

/// A solved challenge that passed [`ProofGate::verify`], to be spent by the answer.
#[derive(Debug)]
pub struct VerifiedProof {
    /// `None` for an answer without a proof in test mode.
    opened: Option<OpenedProof>,
    target: ProofTarget,
    slugs: Vec<String>,
    /// The lock keys storing this answer sets, with their lifetimes.
    locks: Vec<(String, Duration)>,
    is_spent: Cell<bool>,
    cache: Cache,
}

impl VerifiedProof {
    /// Rejects naming an upload made with another challenge that no stored answer has spent, with
    /// 422 `upload_awaits_answer_proof`. Unlocked; [`Self::spend`] repeats it under the lock.
    async fn verify_uploads_are_paid_for(
        &self,
        conn: &mut PgConnection,
        file_upload_ids: &[Uuid],
    ) -> Result<(), ControllerError> {
        let Some(opened) = &self.opened else {
            return Ok(());
        };
        if file_upload_ids.is_empty() {
            return Ok(());
        }
        let own_digest = altcha_spent_challenges::signature_digest(&opened.signature);
        if models::exercise_answer_uploads::is_any_awaiting_another_answer_proof(
            conn,
            file_upload_ids,
            &own_digest,
        )
        .await?
        {
            return Err(ProofRefusal::UploadAwaitsProof.into());
        }
        Ok(())
    }

    /// Spends the challenge inside the transaction that stores the answer, after re-checking the
    /// named uploads, which the caller has locked. 422 `answer_proof_invalid` when it expired while
    /// waiting or a concurrent answer spent it first.
    pub async fn spend(
        &self,
        conn: &mut PgConnection,
        file_upload_ids: &[Uuid],
    ) -> Result<(), ControllerError> {
        let Some(opened) = &self.opened else {
            self.is_spent.set(true);
            return Ok(());
        };
        self.verify_uploads_are_paid_for(conn, file_upload_ids)
            .await?;
        if opened.expires_at <= Utc::now() {
            return Err(ProofRefusal::Invalid.into());
        }
        if !altcha_spent_challenges::try_spend(conn, &opened.signature, opened.expires_at).await? {
            return Err(ProofRefusal::Invalid.into());
        }
        self.is_spent.set(true);
        // Only the named uploads, which the caller holds locks on: the spent row already frees the
        // rest, and locking them here could deadlock with another answer sending this challenge.
        models::exercise_answer_uploads::settle_answer_proof(
            conn,
            file_upload_ids,
            &altcha_spent_challenges::signature_digest(&opened.signature),
        )
        .await?;
        Ok(())
    }

    /// Counts the answer after its transaction's commit. A failed answer counts only if the spend
    /// survived the commit, and a server-side failure then makes the user's next challenge for the
    /// exercise free, unless this one was. Best effort.
    pub async fn finish(self, conn: &mut PgConnection, outcome: AnswerOutcome) {
        let is_server_side = match outcome {
            AnswerOutcome::Stored => false,
            AnswerOutcome::Failed { is_server_side } => {
                if !self.is_spend_committed(conn).await {
                    return;
                }
                is_server_side
            }
        };
        // Never after a free answer, or one failing payload would grade free forever.
        self.record(is_server_side && !self.is_free()).await;
    }

    /// Whether the spend survived its transaction's commit, which rolls back instead when an error
    /// aborted the transaction.
    async fn is_spend_committed(&self, conn: &mut PgConnection) -> bool {
        if !self.is_spent.get() {
            return false;
        }
        let Some(opened) = &self.opened else {
            return true;
        };
        altcha_spent_challenges::is_spent(conn, &opened.signature)
            .await
            .unwrap_or_else(|error| {
                warn!("Cannot check whether an answer challenge was spent: {error}");
                false
            })
    }

    /// Whether the spent challenge was a free one, granted after a server-side failure.
    fn is_free(&self) -> bool {
        self.opened
            .as_ref()
            .is_some_and(|opened| opened.terms.is_free)
    }

    /// The challenge's member in the Redis windows.
    fn member(&self) -> String {
        self.opened
            .as_ref()
            .map(|opened| opened.terms.challenge_id)
            .unwrap_or_else(Uuid::new_v4)
            .to_string()
    }

    /// The keys holding the challenge's slot among the user's unspent ones.
    fn outstanding_keys(&self) -> Vec<String> {
        self.slugs
            .iter()
            .map(|slug| outstanding_key(self.target.user_id, self.target.kind, slug))
            .collect()
    }

    /// Frees the challenge's slot among the user's unspent ones, once its spend committed.
    async fn release_outstanding(&self) {
        if let Err(error) =
            redis_windows::remove(&self.cache, &self.outstanding_keys(), &self.member()).await
        {
            warn!("Cannot release a spent answer challenge in Redis: {error}");
        }
    }

    /// Counts the answer in Redis and releases its challenge's slot; `grants_free_answer` makes the
    /// user's next challenge for the exercise free. Best effort.
    async fn record(&self, grants_free_answer: bool) {
        let member = self.member();
        let windows = counted_windows(
            self.target.user_id,
            self.slugs.iter().map(String::as_str),
            self.target.kind,
        );
        let mut flags = self.locks.clone();
        if grants_free_answer {
            flags.push((
                free_answer_key(self.target.user_id, self.target.exercise_id),
                FREE_ANSWER_LIFETIME,
            ));
        }
        // Slot release and flags share this round trip.
        if let Err(error) = redis_windows::record(
            &self.cache,
            &windows,
            &member,
            &self.outstanding_keys(),
            &flags,
        )
        .await
        {
            warn!("Cannot count a stored answer in Redis: {error}");
        }
        if let Some(opened) = &self.opened {
            info!(
                target: "answer_proof",
                event = "spent",
                user_id = %self.target.user_id,
                exercise_id = %self.target.exercise_id,
                kind = ?self.target.kind,
                work = opened.terms.work,
                solve_ms = opened.solve_ms,
                "Stored an answer with a spent challenge"
            );
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use base64::Engine;

    pub const TEST_SECRET: &str = "answer-proof-test-secret-intentionally-public";

    /// Proofs over an unreachable Redis, so every count is unavailable.
    pub fn proofs(test_mode: bool) -> AnswerProofs {
        AnswerProofs::new(
            SecretString::new(TEST_SECRET.into()),
            Cache::new("redis://127.0.0.1:1").expect("cache"),
            AnswerProofSettings::default(),
            test_mode,
        )
    }

    /// An unlimited gate over test-mode [`proofs`], for a request without a proof.
    pub fn gate() -> ProofGate {
        ProofGate {
            proofs: web::Data::new(proofs(true)),
            header: None,
            limit: None,
        }
    }

    pub fn target(user_id: Uuid, exercise_id: Uuid, kind: AnswerChallengeKind) -> ProofTarget {
        ProofTarget {
            user_id,
            exercise_id,
            is_exam: false,
            kind,
        }
    }

    /// Issues an answer challenge for the user's answer to the exercise.
    pub async fn issue(
        proofs: &AnswerProofs,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise: &models::exercises::Exercise,
    ) -> Result<AnswerChallenge, ControllerError> {
        let services = proofs.answered_services(conn, exercise.id).await?;
        proofs
            .issue(user_id, exercise, AnswerChallengeKind::Answer, &services)
            .await
    }

    /// Solves `challenge` the way a client would and encodes the header value.
    pub fn solve(challenge: &AnswerChallenge) -> String {
        let challenge: altcha::Challenge =
            serde_json::from_value(challenge.challenge.clone()).expect("challenge");
        let mut options = altcha::SolveChallengeOptions::new(&challenge);
        options.timeout_ms = 0;
        let solution = altcha::solve_challenge(options)
            .expect("solve")
            .expect("a solution");
        let payload = serde_json::json!({ "challenge": challenge, "solution": solution });
        base64::engine::general_purpose::STANDARD.encode(payload.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    fn requirement_terms(work: u32) -> SignedTerms {
        SignedTerms {
            kind: AnswerChallengeKind::Answer,
            challenge_id: Uuid::new_v4(),
            user_id: Uuid::new_v4(),
            exercise_id: Uuid::new_v4(),
            work,
            is_free: false,
        }
    }

    #[test]
    fn signed_terms_survive_a_round_trip_through_a_clients_json() {
        let terms = requirement_terms(1600);
        let encoded = serde_json::to_string(&terms).unwrap();
        let decoded: SignedTerms = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.work, 1600);
        assert!(
            !encoded.contains('.'),
            "floats could come back spelled differently: {encoded}"
        );
    }

    #[test]
    fn an_override_replaces_only_what_it_names() {
        let rule = WindowRuleOverride {
            free: 20,
            full: 30,
            refuse_at: 60,
            lock_seconds: 600,
        };
        let policy = apply_override(
            default_policy("tmc", 4.0),
            &ServicePolicyOverride {
                work_cap_factor: Some(256.0),
                answer_windows: BTreeMap::from([(WindowName::FifteenMinutes, rule)]),
                ..Default::default()
            },
        );
        let defaults = default_policy("tmc", 4.0);
        assert_eq!(policy.cost, 4.0);
        assert_eq!(policy.cap, 256.0);
        assert_eq!(policy.windows[1], WindowRule::new(20, 30, 60, 600));
        assert_eq!(policy.windows[0], defaults.windows[0]);
        assert_eq!(policy.surge_threshold_per_minute, 300);
    }

    #[test]
    fn an_override_with_a_window_out_of_order_is_invalid() {
        let rule = WindowRuleOverride {
            free: 5,
            full: 5,
            refuse_at: 10,
            lock_seconds: 0,
        };
        let invalid = ServicePolicyOverride {
            answer_windows: BTreeMap::from([(WindowName::Minute, rule)]),
            ..Default::default()
        };
        assert!(invalid.validate().is_err());
        assert!(ServicePolicyOverride::default().validate().is_ok());
    }

    #[test]
    fn every_default_policy_is_valid_and_quizzes_get_a_far_larger_allowance_than_tmc() {
        for slug in ["quizzes", "tmc", "example-exercise"] {
            assert!(
                default_policy(slug, 1.0)
                    .windows
                    .iter()
                    .all(WindowRule::is_valid)
            );
        }
        assert!(
            default_policy("quizzes", 1.0).windows[0].free
                > 5 * default_policy("tmc", 1.0).windows[0].free
        );
    }

    #[test]
    fn only_the_day_window_counts_in_buckets() {
        let user = Uuid::new_v4();
        let shapes: Vec<Shape> = user_windows(user, AnswerChallengeKind::Answer, "tmc")
            .iter()
            .map(|window| window.shape)
            .collect();
        assert_eq!(
            shapes,
            vec![
                Shape::Sliding,
                Shape::Sliding,
                Shape::Sliding,
                Shape::Bucketed(DAY_WINDOW_BUCKET)
            ]
        );
        assert_eq!(
            counted_windows(user, ["tmc", "quizzes"], AnswerChallengeKind::Answer).len(),
            2 * windows_per_service(AnswerChallengeKind::Answer)
        );
    }

    #[test]
    fn a_form_challenges_signed_data_is_no_answer_terms() {
        let form_data = serde_json::json!({ "purpose": "signup" });
        assert!(serde_json::from_value::<SignedTerms>(form_data).is_err());
    }

    use crate::test_helper::*;

    async fn insert_answer_upload(conn: &mut PgConnection, exercise: Uuid, user: Uuid) -> Uuid {
        let file_id = models::file_uploads::insert(
            conn,
            "answer.zip",
            &format!("exercise-answer-uploads/{}", Uuid::new_v4()),
            "application/zip",
            Some(user),
            Some(3),
        )
        .await
        .expect("file upload");
        models::exercise_answer_uploads::insert_many(
            conn,
            exercise,
            user,
            &[file_id],
            models::exercise_answer_uploads::AnswerUploadOrigin::NativeClient,
        )
        .await
        .expect("binding");
        file_id
    }

    /// Gives the exercise a task of a service of its own, so challenges for it count something.
    async fn add_task_of_new_service(conn: &mut PgConnection, exercise: Uuid) {
        let slug = format!("answer-proof-test-{}", Uuid::new_v4());
        models::exercise_services::insert_exercise_service(
            conn,
            &models::exercise_services::ExerciseServiceNewOrUpdate {
                name: slug.clone(),
                slug: slug.clone(),
                public_url: "http://example.com".to_string(),
                internal_url: None,
                max_reprocessing_submissions_at_once: 1,
                is_global_admin_only: false,
                is_experimental: false,
            },
        )
        .await
        .expect("service");
        let slide =
            models::exercise_slides::insert(conn, models::PKeyPolicy::Generate, exercise, 0)
                .await
                .expect("slide");
        models::exercise_tasks::insert(
            conn,
            models::PKeyPolicy::Generate,
            models::exercise_tasks::NewExerciseTask {
                exercise_slide_id: slide,
                exercise_type: slug,
                assignment: vec![],
                public_spec: None,
                private_spec: None,
                model_solution_spec: None,
                order_number: 0,
            },
        )
        .await
        .expect("task");
    }

    #[tokio::test]
    async fn a_hard_limit_holds_per_process_while_redis_cannot_count() {
        const LIMIT: HardLimit = HardLimit {
            name: "test",
            windows: &[(Duration::from_secs(60), 2)],
        };
        let proofs = proofs(false);
        let user = Uuid::new_v4();
        for _ in 0..2 {
            proofs
                .enforce_limit(&LIMIT, user)
                .await
                .expect("under the limit");
        }
        assert!(proofs.enforce_limit(&LIMIT, user).await.is_err());
        proofs
            .enforce_limit(&LIMIT, Uuid::new_v4())
            .await
            .expect("another user has their own quota");
    }

    #[tokio::test]
    async fn a_proofless_answer_passes_only_in_test_mode() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let error = proofs(false)
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                None,
                &[],
            )
            .await
            .expect_err("needs a proof");
        assert_eq!(message_key_of(&error), "answer_proof_missing");
        assert!(
            proofs(true)
                .verify(
                    tx.as_mut(),
                    target(user, exercise, AnswerChallengeKind::Answer),
                    None,
                    &[]
                )
                .await
                .is_ok()
        );
        tx.rollback().await;
    }

    #[tokio::test]
    async fn a_solved_challenge_is_accepted_once_for_its_user_exercise_and_kind() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let proofs = proofs(false);
        let exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let challenge = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .unwrap();
        assert_eq!(challenge.reason, None, "uncounted challenges blame nobody");
        let header = solve(&challenge);

        for (user_id, exercise_id, kind) in [
            (Uuid::new_v4(), exercise, AnswerChallengeKind::Answer),
            (user, Uuid::new_v4(), AnswerChallengeKind::Answer),
            (user, exercise, AnswerChallengeKind::Backup),
        ] {
            let error = proofs
                .verify(
                    tx.as_mut(),
                    target(user_id, exercise_id, kind),
                    Some(&header),
                    &[],
                )
                .await
                .expect_err("bound to another user, exercise or kind");
            assert_eq!(message_key_of(&error), "answer_proof_invalid");
        }
        let error = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some("not base64"),
                &[],
            )
            .await
            .expect_err("garbage");
        assert_eq!(message_key_of(&error), "answer_proof_invalid");

        let proof = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&header),
                &[],
            )
            .await
            .unwrap();
        proof.spend(tx.as_mut(), &[]).await.unwrap();
        let error = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&header),
                &[],
            )
            .await
            .expect_err("already spent");
        assert_eq!(message_key_of(&error), "answer_proof_invalid");
        let error = proof
            .spend(tx.as_mut(), &[])
            .await
            .expect_err("a concurrent spend loses");
        assert_eq!(message_key_of(&error), "answer_proof_invalid");
        tx.rollback().await;
    }

    #[tokio::test]
    async fn an_upload_is_usable_only_once_its_challenge_is_spent() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let proofs = proofs(false);
        let exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let upload_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        let upload_proof = proofs
            .verify_for_upload(tx.as_mut(), user, exercise, Some(&upload_challenge))
            .await
            .unwrap()
            .expect("a challenge to bind");
        let file_upload_id = insert_answer_upload(tx.as_mut(), exercise, user).await;
        upload_proof
            .bind(tx.as_mut(), &[file_upload_id])
            .await
            .unwrap();

        let other_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        let other_answer = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&other_challenge),
                &[],
            )
            .await
            .unwrap();
        let error = other_answer
            .verify_uploads_are_paid_for(tx.as_mut(), &[file_upload_id])
            .await
            .expect_err("the upload's challenge is unspent");
        assert_eq!(message_key_of(&error), "upload_awaits_answer_proof");

        let own_answer = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&upload_challenge),
                &[],
            )
            .await
            .unwrap();
        own_answer
            .spend(tx.as_mut(), &[file_upload_id])
            .await
            .unwrap();
        other_answer
            .spend(tx.as_mut(), &[file_upload_id])
            .await
            .expect("a spent challenge's uploads are free to name");
        tx.rollback().await;
    }

    #[tokio::test]
    async fn an_upload_whose_challenge_expired_unspent_no_longer_waits() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let proofs = proofs(false);
        let exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let upload_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        let file_upload_id = insert_answer_upload(tx.as_mut(), exercise, user).await;
        let mut upload_proof = proofs
            .verify_for_upload(tx.as_mut(), user, exercise, Some(&upload_challenge))
            .await
            .unwrap()
            .expect("a challenge to bind");
        upload_proof.expires_at = DateTime::from_timestamp(1_000_000_000, 0).unwrap();
        upload_proof
            .bind(tx.as_mut(), &[file_upload_id])
            .await
            .unwrap();

        let other_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&other_challenge),
                &[],
            )
            .await
            .unwrap()
            .spend(tx.as_mut(), &[file_upload_id])
            .await
            .expect("an expired challenge can never be spent, so it stops guarding the upload");
        tx.rollback().await;
    }

    #[tokio::test]
    async fn an_upload_bound_after_its_challenge_was_spent_does_not_wait() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let proofs = proofs(false);
        let exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let upload_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        let upload_proof = proofs
            .verify_for_upload(tx.as_mut(), user, exercise, Some(&upload_challenge))
            .await
            .unwrap()
            .expect("a challenge to bind");
        proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&upload_challenge),
                &[],
            )
            .await
            .unwrap()
            .spend(tx.as_mut(), &[])
            .await
            .unwrap();
        let file_upload_id = insert_answer_upload(tx.as_mut(), exercise, user).await;
        upload_proof
            .bind(tx.as_mut(), &[file_upload_id])
            .await
            .unwrap();

        let other_challenge = solve(
            &issue(&proofs, tx.as_mut(), user, &exercise_row)
                .await
                .unwrap(),
        );
        proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&other_challenge),
                &[],
            )
            .await
            .unwrap()
            .spend(tx.as_mut(), &[file_upload_id])
            .await
            .expect("no answer can spend the upload's challenge again");
        tx.rollback().await;
    }

    #[tokio::test]
    async fn an_exam_exercise_challenge_stays_cheap_when_redis_is_down() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let proofs = proofs(false);
        add_task_of_new_service(tx.as_mut(), exercise).await;
        let mut exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let course_work = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .unwrap()
            .expected_work;
        exercise_row.exam_id = Some(Uuid::new_v4());
        let exam_work = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .unwrap()
            .expected_work;
        assert!(exam_work * 2 <= course_work, "{exam_work} vs {course_work}");
        tx.rollback().await;
    }

    fn retry_after_of(error: &ControllerError) -> u64 {
        use actix_web::ResponseError;
        let response = error.error_response();
        assert_eq!(
            response.status(),
            actix_web::http::StatusCode::TOO_MANY_REQUESTS
        );
        response
            .headers()
            .get(actix_web::http::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok())
            .expect("a Retry-After in seconds")
    }

    /// Needs `REDIS_URL`; passes vacuously without it.
    #[tokio::test]
    async fn a_full_window_or_a_lock_refuses_until_it_frees_and_the_last_answer_locks() {
        let Some(url) = test_redis_url() else {
            return;
        };
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let cache = Cache::new(&url).expect("cache");
        for _ in 0..50 {
            if cache.initial_connection_successful() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let proofs = AnswerProofs::new(
            SecretString::new(TEST_SECRET.into()),
            cache.clone(),
            AnswerProofSettings::default(),
            true,
        );
        add_task_of_new_service(tx.as_mut(), exercise).await;
        let exercise_row = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let services = proofs
            .answered_services(tx.as_mut(), exercise)
            .await
            .unwrap();
        let slug = services[0].slug.clone();
        let minute = user_windows(user, AnswerChallengeKind::Answer, &slug)[0].clone();
        let refuse_at = services[0].policy.windows[0].refuse_at;

        for i in 0..refuse_at - 1 {
            redis_windows::record(
                &cache,
                std::slice::from_ref(&minute),
                &format!("old-{i}"),
                &[],
                &[],
            )
            .await
            .unwrap();
        }
        let last = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .expect("one answer is left in the minute");
        let proof = proofs
            .verify(
                tx.as_mut(),
                target(user, exercise, AnswerChallengeKind::Answer),
                Some(&solve(&last)),
                &[],
            )
            .await
            .unwrap();
        proof.finish(tx.as_mut(), AnswerOutcome::Stored).await;
        let reading = redis_windows::read(&cache, &[], &[lock_key(user, &slug)], None)
            .await
            .unwrap();
        assert!(
            reading.expiries[0].is_some_and(|left| left > Duration::from_secs(290)),
            "the answer filling the minute locks the service for five minutes"
        );

        let locked = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .expect_err("locked and full");
        assert!((290..=300).contains(&retry_after_of(&locked)));

        cache.invalidate(&lock_key(user, &slug)).await;
        let full = issue(&proofs, tx.as_mut(), user, &exercise_row)
            .await
            .expect_err("the minute is still full");
        assert!((55..=60).contains(&retry_after_of(&full)));

        cache
            .invalidate_matching(&format!("{KEY_PREFIX}:{user}:*"))
            .await;
        tx.rollback().await;
    }
}
