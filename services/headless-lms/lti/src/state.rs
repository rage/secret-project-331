//! Short-lived launch state in Redis. Reads delete, and an unreachable Redis is an error: a replay
//! check that cannot run must not pass.

use std::time::Duration;

use chrono::{DateTime, Utc};
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::library::oauth::generate_access_token;
use headless_lms_utils::cache::Cache;
use headless_lms_utils::stable_digest::stable_digest;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::LtiTarget;
use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::protocol::claims::ClaimedIdentity;
use crate::protocol::deep_linking::DeepLinkingSettings;
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::protocol::roles::LtiClaimedRole;

const REDIS_TIMEOUT: Duration = Duration::from_secs(2);
const PENDING_LAUNCH_KIND: &str = "tool:pending-launch";
/// Long enough to sign up on the way. Short, because the launch holds a name and an email.
pub const PENDING_LAUNCH_TTL: Duration = Duration::from_secs(30 * 60);
/// Longer than any token carrying the nonce should live.
const NONCE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Kept past the token's expiry, because validation allows for clock skew.
const JTI_MARGIN: Duration = Duration::from_secs(5 * 60);
const TOKEN_REFUSAL_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A value kept for a while under a random code that is handed to a browser. Its type decides where, so
/// a code for one thing never finds another.
pub trait Stored: Serialize + DeserializeOwned + Send + Sync {
    /// Its part of the Redis key, starting with our role. A test compares them, so add new types there.
    const KIND: &'static str;
    const TTL: Duration;
}

/// The one use of a nonce or a `jti`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a replayed message must be refused"]
pub(crate) enum Claim {
    First,
    Repeated,
}

impl Claim {
    /// `Err(refusal)` if it was used before.
    pub(crate) fn first_or<E>(self, refusal: E) -> Result<(), E> {
        match self {
            Self::First => Ok(()),
            Self::Repeated => Err(refusal),
        }
    }
}

/// Ids are digested: they come from outside at any length, and a code must not be readable from
/// the key list.
fn redis_key(kind: &str, id: &[&[u8]]) -> String {
    format!("lti:{kind}:{}", stable_digest(id))
}

fn code_key<T: Stored>(code: &SecretString) -> String {
    redis_key(T::KIND, &[code.expose_secret().as_bytes()])
}

const NONCE_KIND: &str = "platform:nonce";
const JTI_KIND: &str = "platform:jti";

/// `duration` in Redis milliseconds, at least 1 because `PX 0` is an error.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

/// How long a `jti` stays claimed when its token expires at `expires_at`.
fn jti_ttl(expires_at: DateTime<Utc>, now: DateTime<Utc>) -> Duration {
    (expires_at - now).to_std().unwrap_or_default() + JTI_MARGIN
}

/// A stored value that does not (de)serialize. Leaves out serde's message, which can quote the value.
fn json_error(kind: &str, error: &serde_json::Error) -> LtiError {
    LtiError::new(
        LtiErrorType::Util,
        format!("LTI {kind} is not valid: {:?}", error.classify()),
        None,
    )
}

/// A validated launch waiting for the learner on the continue page.
#[derive(Clone, Serialize, Deserialize)]
pub struct PendingLaunch {
    /// The `lti_launches` row, also the reference id on error pages.
    pub launch_id: Uuid,
    /// The `lti_platform_registrations` row.
    pub registration_id: Uuid,
    /// The `lti_platform_deployments` row.
    pub deployment_id: Uuid,
    /// `None` for an anonymous launch, which cannot be linked to an account.
    pub sub: Option<ExternalId>,
    pub content: LaunchContent,
    pub roles: Vec<LtiClaimedRole>,
    /// The language the platform showed, from `launch_presentation.locale`. Unchecked text.
    pub locale: Option<String>,
    /// The login says it came from the picker's relay page in the platform's frame. Unsigned, so never
    /// proof of anything: it only tells which way to hand over the answer.
    pub from_frame: bool,
    pub platform_name: String,
    /// For the confirmation page and the sign-up prefill only.
    pub identity: ClaimedIdentity,
}

/// What a waiting launch is for.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchContent {
    /// Opens the target.
    Open {
        target: LtiTarget,
        /// The `lti_platform_resource_links` row.
        resource_link_id: Uuid,
        /// As the platform sent it. Only a [`ReturnUrl`](crate::tool::linking::ReturnUrl) may be used.
        return_url: Option<String>,
    },
    /// Opens the content picker.
    Pick(DeepLinkingSettings),
}

impl LaunchContent {
    pub(crate) fn message_type(&self) -> LtiMessageType {
        match self {
            Self::Open { .. } => LtiMessageType::ResourceLinkRequest,
            Self::Pick(_) => LtiMessageType::DeepLinkingRequest,
        }
    }

    pub(crate) fn target(&self) -> Option<LtiTarget> {
        match self {
            Self::Open { target, .. } => Some(*target),
            Self::Pick(_) => None,
        }
    }
}

/// What it takes to get a [`PendingLaunch`] back, which is why that is not [`Stored`]. Neither part works
/// alone, nor tells the other. It stays the same until the launch is over.
pub struct LaunchTicket {
    /// For the URL of the continue page.
    pub code: SecretString,
    /// Proves which browser made the launch. Only for its HttpOnly cookie: never put it in a URL, a
    /// body or a log.
    pub browser_secret: SecretString,
}

impl LaunchTicket {
    /// The secret is part of the lookup, digested like the code, so there is nothing to compare in
    /// constant time and no way to see that only the code was right.
    fn key(&self) -> String {
        let parts = [&self.code, &self.browser_secret].map(|part| part.expose_secret().as_bytes());
        redis_key(PENDING_LAUNCH_KIND, &parts)
    }
}

/// Why a tool last got no access token, for the admin who set it up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LtiTokenRefusal {
    pub code: LtiErrorCode,
    pub refused_at: DateTime<Utc>,
}

fn token_refusal_key(tool_registration_id: Uuid) -> String {
    format!("lti:platform:token-refusal:{tool_registration_id}")
}

/// The Redis store of both roles.
#[derive(Clone)]
pub struct LtiStateStore {
    cache: Cache,
}

impl LtiStateStore {
    /// A store in the Redis of `cache`.
    pub fn new(cache: Cache) -> Self {
        Self { cache }
    }

    /// Stores the value and returns the random code that finds it.
    pub async fn put<T: Stored>(&self, value: &T) -> LtiResult<SecretString> {
        let code = SecretString::from(generate_access_token());
        self.set(T::KIND, code_key::<T>(&code), value, T::TTL)
            .await?;
        Ok(code)
    }

    /// Reads without using it up; `None` if unknown, used or expired. Anything that acts on it takes it.
    pub(crate) async fn peek<T: Stored>(&self, code: &SecretString) -> LtiResult<Option<T>> {
        self.read(T::KIND, redis::pipe().cmd("GET").arg(code_key::<T>(code)))
            .await
    }

    /// As [`Self::peek`], and starts its lifetime anew.
    pub(crate) async fn renew<T: Stored>(&self, code: &SecretString) -> LtiResult<Option<T>> {
        self.read(
            T::KIND,
            redis::pipe()
                .cmd("GETEX")
                .arg(code_key::<T>(code))
                .arg("PX")
                .arg(millis(T::TTL)),
        )
        .await
    }

    /// Reads and deletes; `None` if unknown, used or expired.
    pub(crate) async fn take<T: Stored>(&self, code: &SecretString) -> LtiResult<Option<T>> {
        self.read(
            T::KIND,
            redis::pipe().cmd("GETDEL").arg(code_key::<T>(code)),
        )
        .await
    }

    /// Keeps only the latest, and only while Redis does: nothing depends on it.
    pub(crate) async fn remember_token_refusal(
        &self,
        tool_registration_id: Uuid,
        code: LtiErrorCode,
    ) {
        let refusal = LtiTokenRefusal {
            code,
            refused_at: Utc::now(),
        };
        let key = token_refusal_key(tool_registration_id);
        self.cache
            .cache_json(key, &refusal, TOKEN_REFUSAL_TTL)
            .await;
    }

    /// The latest refusal of the last week. `None` also if Redis has lost it.
    pub async fn last_token_refusal(&self, tool_registration_id: Uuid) -> Option<LtiTokenRefusal> {
        self.cache
            .get_json(token_refusal_key(tool_registration_id))
            .await
    }

    /// Marks the nonce of a tool's message used for a day.
    pub(crate) async fn claim_nonce(&self, registration_id: Uuid, nonce: &str) -> LtiResult<Claim> {
        self.claim(NONCE_KIND, registration_id, nonce, NONCE_TTL)
            .await
    }

    /// Marks the `jti` of a tool's token used until the token expires.
    pub(crate) async fn claim_jti(
        &self,
        registration_id: Uuid,
        jti: &str,
        expires_at: DateTime<Utc>,
    ) -> LtiResult<Claim> {
        let ttl = jti_ttl(expires_at, Utc::now());
        self.claim(JTI_KIND, registration_id, jti, ttl).await
    }

    /// Stores a launch for the continue page.
    pub async fn put_pending_launch(&self, launch: &PendingLaunch) -> LtiResult<LaunchTicket> {
        let ticket = LaunchTicket {
            code: generate_access_token().into(),
            browser_secret: generate_access_token().into(),
        };
        self.set(
            PENDING_LAUNCH_KIND,
            ticket.key(),
            launch,
            PENDING_LAUNCH_TTL,
        )
        .await?;
        Ok(ticket)
    }

    /// Reads and deletes; `None` if unknown, used or expired. A wrong `browser_secret` finds nothing, so
    /// it does not spend the launch either.
    pub async fn take_pending_launch(
        &self,
        ticket: &LaunchTicket,
    ) -> LtiResult<Option<PendingLaunch>> {
        let mut command = redis::pipe();
        command.cmd("GETDEL").arg(ticket.key());
        self.read(PENDING_LAUNCH_KIND, &command).await
    }

    /// Reads without spending the ticket; `None` if unknown, used or expired. Whoever acts on the launch
    /// takes it once that has worked, or before if it must happen only once.
    pub async fn peek_pending_launch(
        &self,
        ticket: &LaunchTicket,
    ) -> LtiResult<Option<PendingLaunch>> {
        let mut command = redis::pipe();
        command.cmd("GET").arg(ticket.key());
        self.read(PENDING_LAUNCH_KIND, &command).await
    }

    async fn set(
        &self,
        kind: &str,
        key: String,
        value: &impl Serialize,
        ttl: Duration,
    ) -> LtiResult<()> {
        let json = serde_json::to_string(value).map_err(|error| json_error(kind, &error))?;
        let mut pipeline = redis::pipe();
        pipeline
            .cmd("SET")
            .arg(key)
            .arg(json)
            .arg("PX")
            .arg(millis(ttl))
            .ignore();
        self.cache
            .run_pipeline::<()>(&pipeline, REDIS_TIMEOUT)
            .await?;
        Ok(())
    }

    /// Runs a command that answers with a stored value or nothing.
    async fn read<T: DeserializeOwned>(
        &self,
        kind: &str,
        command: &redis::Pipeline,
    ) -> LtiResult<Option<T>> {
        let (json,): (Option<String>,) = self.cache.run_pipeline(command, REDIS_TIMEOUT).await?;
        json.map(|json| serde_json::from_str(&json).map_err(|error| json_error(kind, &error)))
            .transpose()
    }

    /// `NX` makes check and mark one step, so of two concurrent claims exactly one is the first.
    async fn claim(
        &self,
        kind: &str,
        registration_id: Uuid,
        id: &str,
        ttl: Duration,
    ) -> LtiResult<Claim> {
        let mut pipeline = redis::pipe();
        pipeline
            .cmd("SET")
            .arg(redis_key(
                kind,
                &[registration_id.as_bytes(), id.as_bytes()],
            ))
            .arg(1)
            .arg("NX")
            .arg("PX")
            .arg(millis(ttl));
        let (reply,): (Option<String>,) = self.cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
        Ok(match reply {
            Some(_) => Claim::First,
            None => Claim::Repeated,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use chrono::TimeDelta;

    use super::*;
    use crate::platform::deep_link::PickingRecord;
    use crate::platform::launch::{LaunchRecord, NoticeRecord};
    use crate::tool::deep_linking::{Picking, Submission};
    use crate::tool::launch::LoginState;

    /// Tests share one Redis; random ids keep their keys apart.
    async fn connected_store() -> LtiStateStore {
        let url = std::env::var("REDIS_URL").expect("these tests need REDIS_URL");
        let cache = Cache::new(&url).expect("REDIS_URL is set but not a usable Redis URL");
        for _ in 0..50 {
            if cache.initial_connection_successful() {
                return LtiStateStore::new(cache);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("REDIS_URL is set but Redis cannot be reached");
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Note(i32);

    impl Stored for Note {
        const KIND: &'static str = "test:note";
        const TTL: Duration = Duration::from_secs(60);
    }

    /// Looks like a [`Note`], but is something else.
    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct BriefNote(i32);

    impl Stored for BriefNote {
        const KIND: &'static str = "test:brief-note";
        const TTL: Duration = Duration::from_millis(50);
    }

    fn pending_launch() -> PendingLaunch {
        PendingLaunch {
            launch_id: Uuid::new_v4(),
            registration_id: Uuid::new_v4(),
            deployment_id: Uuid::new_v4(),
            sub: "sub".try_into().ok(),
            content: LaunchContent::Open {
                target: LtiTarget::Exam(Uuid::new_v4()),
                resource_link_id: Uuid::new_v4(),
                return_url: Some("https://platform.example/return".to_string()),
            },
            roles: vec![],
            locale: Some("fi-FI".to_string()),
            from_frame: true,
            platform_name: "Platform".to_string(),
            identity: ClaimedIdentity {
                name: Some("Ää Öö".into()),
                ..Default::default()
            },
        }
    }

    fn as_json(launch: &Option<PendingLaunch>) -> serde_json::Value {
        serde_json::to_value(launch).unwrap()
    }

    fn ticket(code: &str, browser_secret: &str) -> LaunchTicket {
        LaunchTicket {
            code: code.into(),
            browser_secret: browser_secret.into(),
        }
    }

    async fn ttl_ms(store: &LtiStateStore, key: &str) -> i64 {
        let mut pipeline = redis::pipe();
        pipeline.cmd("PTTL").arg(key);
        let (ttl,): (i64,) = store
            .cache
            .run_pipeline(&pipeline, REDIS_TIMEOUT)
            .await
            .unwrap();
        ttl
    }

    #[test]
    fn a_jti_outlives_its_token() {
        let now = Utc::now();
        assert_eq!(
            jti_ttl(now + TimeDelta::seconds(60), now),
            Duration::from_secs(60) + JTI_MARGIN
        );
        assert_eq!(jti_ttl(now - TimeDelta::seconds(60), now), JTI_MARGIN);
    }

    #[test]
    fn an_invalid_value_is_not_quoted_in_the_error() {
        let error = serde_json::from_str::<u32>("\"Secret Name\"").unwrap_err();
        let error = json_error(PENDING_LAUNCH_KIND, &error);
        assert!(!format!("{error:?} {error}").contains("Secret Name"));
    }

    #[test]
    fn every_kind_differs() {
        let kinds = [
            LoginState::KIND,
            PENDING_LAUNCH_KIND,
            Picking::KIND,
            Submission::KIND,
            LaunchRecord::KIND,
            NoticeRecord::KIND,
            PickingRecord::KIND,
            NONCE_KIND,
            JTI_KIND,
        ];
        assert_eq!(HashSet::from(kinds).len(), kinds.len());
    }

    #[tokio::test]
    async fn an_unreachable_redis_is_an_error_everywhere() {
        let store = LtiStateStore::new(Cache::new("redis://127.0.0.1:1").unwrap());
        let id = Uuid::new_v4();
        assert!(store.put(&Note(1)).await.is_err());
        assert!(store.peek::<Note>(&"c".into()).await.is_err());
        assert!(store.renew::<Note>(&"c".into()).await.is_err());
        assert!(store.take::<Note>(&"c".into()).await.is_err());
        assert!(store.claim_nonce(id, "n").await.is_err());
        assert!(store.claim_jti(id, "j", Utc::now()).await.is_err());
        assert!(store.put_pending_launch(&pending_launch()).await.is_err());
        let ticket = ticket("c", "b");
        assert!(store.take_pending_launch(&ticket).await.is_err());
        assert!(store.peek_pending_launch(&ticket).await.is_err());
    }

    #[tokio::test]
    async fn a_stored_value_is_taken_once_and_only_as_its_own_type() {
        let store = connected_store().await;
        let code = store.put(&Note(1)).await.unwrap();
        assert_eq!(store.take::<BriefNote>(&code).await.unwrap(), None);
        let as_ticket = ticket(code.expose_secret(), code.expose_secret());
        let as_launch = store.take_pending_launch(&as_ticket).await;
        assert!(as_launch.unwrap().is_none());
        for expected in [Some(Note(1)), None] {
            assert_eq!(store.take::<Note>(&code).await.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn a_peek_changes_nothing_and_a_renewal_only_the_lifetime() {
        let store = connected_store().await;
        let code = store.put(&Note(1)).await.unwrap();
        let key = code_key::<Note>(&code);
        let before = ttl_ms(&store, &key).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        for _ in 0..2 {
            assert_eq!(store.peek(&code).await.unwrap(), Some(Note(1)));
        }
        let after_peek = ttl_ms(&store, &key).await;
        assert!(after_peek < before);
        assert_eq!(store.renew(&code).await.unwrap(), Some(Note(1)));
        assert!(ttl_ms(&store, &key).await > after_peek);
        assert_eq!(store.take(&code).await.unwrap(), Some(Note(1)));
        assert_eq!(store.peek::<Note>(&code).await.unwrap(), None);
        assert_eq!(store.renew::<Note>(&code).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_pending_launch_comes_back_whole_and_is_taken_once() {
        let store = connected_store().await;
        let launch = pending_launch();
        let ticket = store.put_pending_launch(&launch).await.unwrap();
        let mut left = ttl_ms(&store, &ticket.key()).await;
        // A peek neither spends it nor prolongs it.
        for _ in 0..2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let peeked = store.peek_pending_launch(&ticket).await.unwrap();
            assert_eq!(as_json(&peeked), as_json(&Some(launch.clone())));
            let left_after = ttl_ms(&store, &ticket.key()).await;
            assert!(left_after < left, "{left_after} of {left}");
            left = left_after;
        }
        for expected in [Some(launch), None] {
            let taken = store.take_pending_launch(&ticket).await.unwrap();
            assert_eq!(as_json(&taken), as_json(&expected));
        }
        assert!(store.peek_pending_launch(&ticket).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_pending_launch_needs_both_parts_of_its_own_ticket() {
        let store = connected_store().await;
        let launch = pending_launch();
        let own = store.put_pending_launch(&launch).await.unwrap();
        let again = store.put_pending_launch(&launch).await.unwrap();
        let [code, secret, other_secret] = [&own.code, &own.browser_secret, &again.browser_secret]
            .map(ExposeSecret::expose_secret);
        assert_ne!(code, secret);
        assert_ne!(secret, other_secret);
        for wrong in ["", code, other_secret] {
            let wrong = ticket(code, wrong);
            assert!(store.peek_pending_launch(&wrong).await.unwrap().is_none());
            assert!(store.take_pending_launch(&wrong).await.unwrap().is_none());
        }
        // None of that spent it.
        let taken = store.take_pending_launch(&own).await.unwrap();
        assert_eq!(as_json(&taken), as_json(&Some(launch)));
    }

    #[tokio::test]
    async fn a_nonce_or_jti_is_claimed_once_per_registration() {
        let store = connected_store().await;
        let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
        let expires_at = Utc::now() + TimeDelta::seconds(60);
        for (registration_id, expected) in [
            (first, Claim::First),
            (first, Claim::Repeated),
            (second, Claim::First),
        ] {
            let nonce = store.claim_nonce(registration_id, "same").await;
            assert_eq!(nonce.unwrap(), expected);
            let jti = store.claim_jti(registration_id, "same", expires_at).await;
            assert_eq!(jti.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn one_of_many_concurrent_claims_is_the_first() {
        let store = connected_store().await;
        let id = Uuid::new_v4();
        let mut claims = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let store = store.clone();
            claims.spawn(async move { store.claim_nonce(id, "n").await.unwrap() });
        }
        let claims = claims.join_all().await;
        let first = claims.iter().filter(|claim| **claim == Claim::First);
        assert_eq!(first.count(), 1);
    }

    #[tokio::test]
    async fn values_and_claims_expire() {
        let store = connected_store().await;
        let id = Uuid::new_v4();
        let ttl = BriefNote::TTL;
        let code = store.put(&BriefNote(1)).await.unwrap();
        let first = store.claim("test:claim", id, "j", ttl).await;
        assert_eq!(first.unwrap(), Claim::First);
        tokio::time::sleep(ttl * 4).await;
        assert_eq!(store.take::<BriefNote>(&code).await.unwrap(), None);
        let again = store.claim("test:claim", id, "j", ttl).await;
        assert_eq!(again.unwrap(), Claim::First);
    }

    #[tokio::test]
    async fn every_key_gets_the_lifetime_of_its_kind() {
        let store = connected_store().await;
        let id = Uuid::new_v4();
        let expires_at = Utc::now() + TimeDelta::seconds(600);
        let code = store.put(&Note(1)).await.unwrap();
        let launch = store.put_pending_launch(&pending_launch()).await.unwrap();
        let nonce = store.claim_nonce(id, "n").await;
        let jti = store.claim_jti(id, "j", expires_at).await;
        assert_eq!((nonce.unwrap(), jti.unwrap()), (Claim::First, Claim::First));

        for (key, ttl) in [
            (code_key::<Note>(&code), Note::TTL),
            (launch.key(), PENDING_LAUNCH_TTL),
            (redis_key(NONCE_KIND, &[id.as_bytes(), b"n"]), NONCE_TTL),
            (
                redis_key(JTI_KIND, &[id.as_bytes(), b"j"]),
                Duration::from_secs(600) + JTI_MARGIN,
            ),
        ] {
            let left = ttl_ms(&store, &key).await;
            let ttl = i64::try_from(ttl.as_millis()).unwrap();
            assert!(
                (ttl - 30_000..=ttl).contains(&left),
                "{key}: {left} of {ttl}"
            );
        }
    }
}
