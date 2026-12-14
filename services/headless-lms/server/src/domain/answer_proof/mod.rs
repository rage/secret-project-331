//! The proof of work every stored answer needs: graded submits, pastes and backups, from the
//! browser and from native clients, and the uploads they name.
//!
//! A client fetches a challenge bound to the user and the exercise from [`AnswerProofs::issue`],
//! solves it, and sends the solution in [`ANSWER_PROOF_HEADER`]. The code that stores the answer
//! checks it with [`AnswerProofs::verify`] before its transaction, spends it with
//! [`VerifiedProof::spend`] inside the transaction once the cheap checks have passed, and counts the
//! stored answer with [`VerifiedProof::record`] after the commit. Spent challenges live in Postgres;
//! the counts that set the difficulty live in Redis, per user and exercise service and globally per
//! service, see [`difficulty`].
//!
//! An upload names a solved challenge too, and stays unusable until a stored answer spends that
//! challenge: the answer that spends it, or any later one once it has been spent or has expired.

pub mod difficulty;

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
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
    BACKUP_COST, BACKUP_FREE_PER_WINDOW, Conditions, IssuedTerms, Requirement, SURGE_WINDOW,
    ServiceLoad, ServicePolicy, USER_WINDOW, permille,
};
use crate::domain::proof_of_work;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::domain::redis_windows::{self, Window};
use crate::prelude::*;

/// Shorter than the account forms' ten minutes: a client solves right before it sends.
pub const CHALLENGE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Challenges one user may fetch, across exercises.
const ISSUE_LIMIT: HardLimit = HardLimit {
    name: "answer_challenges",
    windows: &[(Duration::from_secs(60), 120)],
};
/// Unspent challenges a user may hold per exercise service: at least this, or the service's free
/// allowance if larger, so a page of quizzes can hold one per quiz.
const MIN_OUTSTANDING_PER_SERVICE: u64 = 10;
/// How long the free answer [`AnswerProofs::grant_free_answer`] grants waits to be fetched.
const FREE_ANSWER_LIFETIME: Duration = Duration::from_secs(15 * 60);
const KEY_PREFIX: &str = "answers";

/// A per-user cap on a costly request, checked by [`AnswerProofs::enforce_limit`].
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
    pub free_answers_per_10_minutes: Option<u64>,
    pub surge_threshold_per_minute: Option<u64>,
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
    /// By service slug.
    user_counts: BTreeMap<String, u64>,
    surge_factor_permille: u64,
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

/// An exercise service an answer goes to.
#[derive(Debug, Clone)]
struct AnsweredService {
    slug: String,
    policy: ServicePolicy,
}

fn answers_key(user_id: Uuid, slug: &str) -> String {
    format!("{KEY_PREFIX}:{user_id}:answers:{slug}")
}

fn backups_key(user_id: Uuid, slug: &str) -> String {
    format!("{KEY_PREFIX}:{user_id}:backups:{slug}")
}

fn outstanding_key(user_id: Uuid, slug: &str) -> String {
    format!("{KEY_PREFIX}:{user_id}:outstanding:{slug}")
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

/// The windows an answer of `kind` to the services counts in: per service, the user's and the
/// surge window for an answer, the user's backup window for a backup. [`AnswerProofs::conditions`]
/// reads the counts back in this order.
fn counted_windows<'a>(
    user_id: Uuid,
    slugs: impl IntoIterator<Item = &'a str>,
    kind: AnswerChallengeKind,
) -> Vec<Window> {
    let counting = |key, length| Window {
        key,
        length,
        limit: None,
    };
    slugs
        .into_iter()
        .flat_map(|slug| match kind {
            AnswerChallengeKind::Answer => vec![
                counting(answers_key(user_id, slug), USER_WINDOW),
                counting(surge_key(slug), SURGE_WINDOW),
            ],
            AnswerChallengeKind::Backup => {
                vec![counting(backups_key(user_id, slug), USER_WINDOW)]
            }
        })
        .collect()
}

/// The policy a service gets before overrides: quizzes are answered many to a page, tmc answers
/// are costly to grade.
fn default_policy(slug: &str, declared_cost: f64) -> ServicePolicy {
    let (free_answers_per_window, surge_threshold_per_minute) = match slug {
        "quizzes" => (150, 3000),
        "tmc" => (20, 300),
        _ => (30, 600),
    };
    ServicePolicy {
        cost: declared_cost,
        free_answers_per_window,
        surge_threshold_per_minute,
    }
}

fn apply_override(
    mut policy: ServicePolicy,
    policy_override: &ServicePolicyOverride,
) -> ServicePolicy {
    if let Some(cost) = policy_override.submission_cost {
        policy.cost = cost;
    }
    if let Some(free) = policy_override.free_answers_per_10_minutes {
        policy.free_answers_per_window = free;
    }
    if let Some(threshold) = policy_override.surge_threshold_per_minute {
        policy.surge_threshold_per_minute = threshold;
    }
    policy
}

fn too_many_requests(retry_after: Duration) -> ControllerError {
    controller_err!(
        TooManyRequests(Some(retry_after)),
        "Too many requests; try again later.".to_string()
    )
}

fn missing_proof() -> ControllerError {
    controller_err!(
        BadRequest,
        format!("Storing an answer needs a solved challenge in the {ANSWER_PROOF_HEADER} header.")
    )
    .with_message_key(MessageKey::AnswerProofMissing)
}

fn invalid_proof() -> ControllerError {
    controller_err!(
        BadRequest,
        "The answer's challenge solution was not accepted. Fetch a new challenge.".to_string()
    )
    .with_message_key(MessageKey::AnswerProofInvalid)
}

fn stale_proof() -> ControllerError {
    controller_err!(
        Conflict,
        "Sending answers takes more work than when the challenge was issued. Fetch a new challenge and send the answer again.".to_string()
    )
    .with_message_key(MessageKey::AnswerProofStale)
}

fn upload_awaits_proof() -> ControllerError {
    controller_err!(
        BadRequest,
        "The answer names an upload whose challenge has not been spent. Upload the files again with this answer's challenge.".to_string()
    )
    .with_message_key(MessageKey::UploadAwaitsAnswerProof)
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

    async fn answered_services(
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

    /// What the work depends on now; [`Conditions::Uncounted`] when Redis cannot say.
    async fn conditions(
        &self,
        user_id: Uuid,
        services: &[AnsweredService],
        kind: AnswerChallengeKind,
    ) -> Conditions {
        let windows = counted_windows(
            user_id,
            services.iter().map(|service| service.slug.as_str()),
            kind,
        );
        let counts = match redis_windows::count(&self.cache, &windows).await {
            Ok(counts) if counts.len() == windows.len() => counts,
            Ok(_) | Err(_) => {
                warn!(
                    "Cannot count answers in Redis; issuing answer challenges at the raised fixed difficulty"
                );
                let cost = match kind {
                    AnswerChallengeKind::Answer => {
                        difficulty::highest_cost(services.iter().map(|service| service.policy.cost))
                    }
                    AnswerChallengeKind::Backup => BACKUP_COST,
                };
                return Conditions::Uncounted { cost };
            }
        };
        let loads = match kind {
            AnswerChallengeKind::Answer => services
                .iter()
                .zip(counts.chunks(2))
                .map(|(service, counts)| ServiceLoad {
                    policy: service.policy.clone(),
                    user_count: counts[0],
                    surge_count: counts[1],
                })
                .collect(),
            AnswerChallengeKind::Backup => counts
                .into_iter()
                .map(|user_count| ServiceLoad {
                    policy: ServicePolicy {
                        cost: BACKUP_COST,
                        free_answers_per_window: BACKUP_FREE_PER_WINDOW,
                        surge_threshold_per_minute: 0,
                    },
                    user_count,
                    surge_count: 0,
                })
                .collect(),
        };
        Conditions::Counted(loads)
    }

    fn requirement(&self, conditions: &Conditions, is_exam: bool) -> Requirement {
        difficulty::requirement(
            self.base_work(),
            conditions,
            is_exam,
            self.settings.is_ramping_disabled,
        )
    }

    /// A fresh challenge for the user's next answer of `kind` to the exercise. Refused with 429
    /// when the user fetches challenges too fast or holds too many unspent ones for a service.
    pub async fn issue(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise: &models::exercises::Exercise,
        kind: AnswerChallengeKind,
    ) -> Result<AnswerChallenge, ControllerError> {
        let services = self.answered_services(conn, exercise.id).await?;
        let challenge_id = Uuid::new_v4();
        let mut admission = hard_limit_windows(&ISSUE_LIMIT, user_id);
        admission.extend(services.iter().map(|service| {
            Window {
                key: outstanding_key(user_id, &service.slug),
                length: CHALLENGE_LIFETIME,
                limit: Some(
                    service
                        .policy
                        .free_answers_per_window
                        .max(MIN_OUTSTANDING_PER_SERVICE),
                ),
            }
        }));
        match redis_windows::admit(&self.cache, &admission, &challenge_id.to_string()).await {
            Ok(Ok(())) => {}
            Ok(Err(refusal)) => {
                return Err(controller_err!(
                    TooManyRequests(Some(refusal.retry_after)),
                    "Too many answer challenges requested; send the answers you have challenges for, or wait.".to_string()
                ));
            }
            Err(error) => {
                warn!(
                    "Cannot limit answer challenge issuance in Redis, limiting it per process: {error}"
                );
                self.enforce_in_process(&ISSUE_LIMIT, user_id)?;
            }
        }
        let is_free = kind == AnswerChallengeKind::Answer
            && redis_windows::take_flag(&self.cache, &free_answer_key(user_id, exercise.id))
                .await
                .unwrap_or(false);
        let conditions = if is_free {
            Conditions::Free
        } else {
            self.conditions(user_id, &services, kind).await
        };
        let requirement = self.requirement(&conditions, exercise.exam_id.is_some());
        let issued_at = Utc::now();
        // The signature covers whole seconds, so the advertised expiry must too.
        let expires_at = (issued_at
            + chrono::Duration::from_std(CHALLENGE_LIFETIME).unwrap_or(chrono::Duration::zero()))
        .trunc_subsecs(0);
        let terms = SignedTerms {
            kind,
            challenge_id,
            user_id,
            exercise_id: exercise.id,
            work: requirement.work,
            user_counts: services
                .iter()
                .map(|service| service.slug.clone())
                .zip(requirement.user_counts.iter().copied())
                .collect(),
            surge_factor_permille: permille(requirement.surge_factor),
            is_free,
        };
        let data: BTreeMap<String, serde_json::Value> =
            match serde_json::to_value(&terms).map_err(anyhow::Error::from)? {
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

    /// Checks `header`, the solution sent with an answer of `kind` to the exercise: signature,
    /// expiry, solution, user, exercise, kind, unspent, not stale, and that the named uploads were
    /// made with it or with a no longer pending challenge. Spends nothing, except a stale
    /// challenge, so the retry can name the uploads made with it. Errors with 422
    /// `answer_proof_missing`, `answer_proof_invalid` or `upload_awaits_answer_proof`, or 409
    /// `answer_proof_stale`.
    #[allow(clippy::too_many_arguments)]
    pub async fn verify(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        exercise_id: Uuid,
        is_exam: bool,
        kind: AnswerChallengeKind,
        header: Option<&str>,
        file_upload_ids: &[Uuid],
    ) -> Result<VerifiedProof, ControllerError> {
        // Here, outside the answer's transaction: a failed cleanup must not block storing an answer.
        if let Err(error) = proof_of_work::delete_expired_occasionally(conn).await {
            warn!("Cannot delete expired spent answer challenges: {error}");
        }
        let opened = self.open(conn, user_id, exercise_id, header).await?;
        if opened
            .as_ref()
            .is_some_and(|opened| opened.terms.kind != kind)
        {
            return Err(invalid_proof());
        }
        let services = self.answered_services(conn, exercise_id).await?;
        let proof = VerifiedProof {
            opened,
            user_id,
            exercise_id,
            kind,
            slugs: services
                .iter()
                .map(|service| service.slug.clone())
                .collect(),
            is_spent: Cell::new(false),
        };
        let Some(opened) = &proof.opened else {
            return Ok(proof);
        };
        let terms = &opened.terms;
        if !terms.is_free
            && let conditions @ Conditions::Counted(_) =
                self.conditions(user_id, &services, kind).await
        {
            let now = self.requirement(&conditions, is_exam);
            let issued = IssuedTerms {
                work: terms.work,
                user_counts: services
                    .iter()
                    .map(|service| terms.user_counts.get(&service.slug).copied().unwrap_or(0))
                    .collect(),
                surge_factor_permille: terms.surge_factor_permille,
            };
            if difficulty::is_stale(&issued, &now) {
                info!(
                    target: "answer_proof",
                    event = "stale",
                    %user_id,
                    %exercise_id,
                    issued_work = issued.work,
                    work = now.work,
                    "Refused a stale answer challenge"
                );
                let mut tx = conn.begin().await?;
                proof.spend(&mut tx, &[]).await?;
                tx.commit().await?;
                proof.release_outstanding(self).await;
                return Err(stale_proof());
            }
        }
        proof
            .verify_uploads_are_paid_for(conn, file_upload_ids)
            .await?;
        Ok(proof)
    }

    /// Checks `header` on an upload for the exercise and returns the challenge to bind the uploads
    /// to, or `None` for an upload without a proof in test mode. Accepts either kind, and does not
    /// check staleness: the answer naming the uploads does.
    pub async fn verify_for_upload(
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
            return Err(missing_proof());
        };
        let opened = self.decode(payload)?;
        if opened.terms.user_id != user_id || opened.terms.exercise_id != exercise_id {
            return Err(invalid_proof());
        }
        if altcha_spent_challenges::is_spent(conn, &opened.signature).await? {
            return Err(invalid_proof());
        }
        Ok(Some(opened))
    }

    fn decode(&self, payload: &str) -> Result<OpenedProof, ControllerError> {
        let (challenge, solution) =
            proof_of_work::decode_and_verify(payload, self.secret.expose_secret())
                .ok_or_else(invalid_proof)?;
        let signature = challenge.signature.clone().ok_or_else(invalid_proof)?;
        let data = challenge
            .parameters
            .data
            .clone()
            .ok_or_else(invalid_proof)?;
        let terms: SignedTerms =
            serde_json::from_value(serde_json::Value::Object(data.into_iter().collect()))
                .map_err(|_| invalid_proof())?;
        let expires_at = challenge
            .parameters
            .expires_at
            .and_then(|timestamp| DateTime::from_timestamp(timestamp, 0))
            .ok_or_else(invalid_proof)?;
        Ok(OpenedProof {
            signature,
            terms,
            expires_at,
            solve_ms: solution.time,
        })
    }

    /// Makes the user's next answer challenge for the exercise free, after an answer failed on the
    /// server's side. Best effort.
    pub async fn grant_free_answer(&self, user_id: Uuid, exercise_id: Uuid) {
        if let Err(error) = redis_windows::set_flag(
            &self.cache,
            &free_answer_key(user_id, exercise_id),
            FREE_ANSWER_LIFETIME,
        )
        .await
        {
            warn!("Cannot grant a free answer challenge: {error}");
        }
    }

    /// Refuses a request past `limit` for the user with 429 `rate_limited`, counting in this
    /// process alone while Redis cannot count.
    pub async fn enforce_limit(
        &self,
        limit: &HardLimit,
        user_id: Uuid,
    ) -> Result<(), ControllerError> {
        let windows = hard_limit_windows(limit, user_id);
        match redis_windows::admit(&self.cache, &windows, &Uuid::new_v4().to_string()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(refusal)) => Err(too_many_requests(refusal.retry_after)),
            Err(error) => {
                warn!(
                    "Cannot enforce the {} limit in Redis, enforcing it per process: {error}",
                    limit.name
                );
                self.enforce_in_process(limit, user_id)
            }
        }
    }

    fn enforce_in_process(&self, limit: &HardLimit, user_id: Uuid) -> Result<(), ControllerError> {
        self.fallback_limiters(limit)
            .check_key(user_id.to_string())
            .map_err(too_many_requests)
    }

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

fn hard_limit_windows(limit: &HardLimit, user_id: Uuid) -> Vec<Window> {
    limit
        .windows
        .iter()
        .map(|(length, max)| Window {
            key: limit_key(user_id, limit.name, *length),
            length: *length,
            limit: Some(*max),
        })
        .collect()
}

/// A solved challenge an upload sent, from [`AnswerProofs::verify_for_upload`].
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

/// A solved challenge that passed [`AnswerProofs::verify`], to be spent by the answer.
#[derive(Debug)]
pub struct VerifiedProof {
    /// `None` for an answer without a proof in test mode.
    opened: Option<OpenedProof>,
    user_id: Uuid,
    exercise_id: Uuid,
    kind: AnswerChallengeKind,
    slugs: Vec<String>,
    is_spent: Cell<bool>,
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
            return Err(upload_awaits_proof());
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
            return Err(invalid_proof());
        }
        if !altcha_spent_challenges::try_spend(conn, &opened.signature, opened.expires_at).await? {
            return Err(invalid_proof());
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

    /// Whether the spend survived its transaction's commit, which rolls back instead when an error
    /// aborted the transaction. Then the answer counts even if storing it failed after the spend.
    pub async fn is_spend_committed(&self, conn: &mut PgConnection) -> bool {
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

    /// Whether the challenge was a free one from [`AnswerProofs::grant_free_answer`].
    pub fn is_free(&self) -> bool {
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

    /// Frees the challenge's slot among the user's unspent ones, once its spend committed.
    async fn release_outstanding(&self, proofs: &AnswerProofs) {
        let outstanding: Vec<String> = self
            .slugs
            .iter()
            .map(|slug| outstanding_key(self.user_id, slug))
            .collect();
        if let Err(error) = redis_windows::remove(&proofs.cache, &outstanding, &self.member()).await
        {
            warn!("Cannot release a spent answer challenge in Redis: {error}");
        }
    }

    /// Counts the stored answer, after its transaction committed. Best effort.
    pub async fn record(&self, proofs: &AnswerProofs) {
        let member = self.member();
        let windows = counted_windows(
            self.user_id,
            self.slugs.iter().map(String::as_str),
            self.kind,
        );
        if let Err(error) = redis_windows::admit(&proofs.cache, &windows, &member).await {
            warn!("Cannot count a stored answer in Redis: {error}");
        }
        self.release_outstanding(proofs).await;
        if let Some(opened) = &self.opened {
            info!(
                target: "answer_proof",
                event = "spent",
                user_id = %self.user_id,
                exercise_id = %self.exercise_id,
                kind = ?self.kind,
                work = opened.terms.work,
                solve_ms = opened.solve_ms,
                "Stored an answer with a spent challenge"
            );
        }
    }
}

/// The solved challenge an answer request carries in [`ANSWER_PROOF_HEADER`], if any.
#[derive(Debug, Default)]
pub struct AnswerProofHeader(pub Option<String>);

impl AnswerProofHeader {
    pub fn as_deref(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

impl FromRequest for AnswerProofHeader {
    type Error = ControllerError;
    type Future = Ready<Result<Self, ControllerError>>;

    fn from_request(req: &HttpRequest, _payload: &mut actix_http::Payload) -> Self::Future {
        ready(Ok(Self(
            req.headers()
                .get(ANSWER_PROOF_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string),
        )))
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
            user_counts: BTreeMap::from([("tmc".to_string(), 3)]),
            surge_factor_permille: 2500,
            is_free: false,
        }
    }

    #[test]
    fn signed_terms_survive_a_round_trip_through_a_clients_json() {
        let terms = requirement_terms(1600);
        let encoded = serde_json::to_string(&terms).unwrap();
        let decoded: SignedTerms = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.work, 1600);
        assert_eq!(decoded.surge_factor_permille, 2500);
        assert!(
            !encoded.contains('.'),
            "floats could come back spelled differently: {encoded}"
        );
    }

    #[test]
    fn an_override_replaces_only_what_it_names() {
        let policy = apply_override(
            default_policy("tmc", 4.0),
            &ServicePolicyOverride {
                free_answers_per_10_minutes: Some(50),
                ..Default::default()
            },
        );
        assert_eq!(policy.cost, 4.0);
        assert_eq!(policy.free_answers_per_window, 50);
        assert_eq!(policy.surge_threshold_per_minute, 300);
    }

    #[test]
    fn quizzes_get_a_far_larger_allowance_than_tmc() {
        assert!(
            default_policy("quizzes", 1.0).free_answers_per_window
                > 5 * default_policy("tmc", 1.0).free_answers_per_window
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
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
                    user,
                    exercise,
                    false,
                    AnswerChallengeKind::Answer,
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
        let challenge = proofs
            .issue(
                tx.as_mut(),
                user,
                &exercise_row,
                AnswerChallengeKind::Answer,
            )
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
                    user_id,
                    exercise_id,
                    false,
                    kind,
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
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
                Some("not base64"),
                &[],
            )
            .await
            .expect_err("garbage");
        assert_eq!(message_key_of(&error), "answer_proof_invalid");

        let proof = proofs
            .verify(
                tx.as_mut(),
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
                Some(&header),
                &[],
            )
            .await
            .unwrap();
        proof.spend(tx.as_mut(), &[]).await.unwrap();
        let error = proofs
            .verify(
                tx.as_mut(),
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
                .await
                .unwrap(),
        );
        let other_answer = proofs
            .verify(
                tx.as_mut(),
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
                .await
                .unwrap(),
        );
        proofs
            .verify(
                tx.as_mut(),
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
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
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
            &proofs
                .issue(
                    tx.as_mut(),
                    user,
                    &exercise_row,
                    AnswerChallengeKind::Answer,
                )
                .await
                .unwrap(),
        );
        proofs
            .verify(
                tx.as_mut(),
                user,
                exercise,
                false,
                AnswerChallengeKind::Answer,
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
        let course_work = proofs
            .issue(
                tx.as_mut(),
                user,
                &exercise_row,
                AnswerChallengeKind::Answer,
            )
            .await
            .unwrap()
            .expected_work;
        exercise_row.exam_id = Some(Uuid::new_v4());
        let exam_work = proofs
            .issue(
                tx.as_mut(),
                user,
                &exercise_row,
                AnswerChallengeKind::Answer,
            )
            .await
            .unwrap()
            .expected_work;
        assert!(exam_work * 2 <= course_work, "{exam_work} vs {course_work}");
        tx.rollback().await;
    }
}
