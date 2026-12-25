//! This app's signing key and other systems' public keys. One key set serves both roles.

use std::time::Duration;

use chrono::{DateTime, Utc};
use headless_lms_base::config::LtiConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use headless_lms_utils::cache::Cache;
use headless_lms_utils::error::util_error::{UtilError, UtilErrorType, as_util_error};
use headless_lms_utils::safe_fetch::{AllowedTargets, get_json};
use jsonwebtoken::jwk::{Jwk, JwkSet, PublicKeyUse, ThumbprintHash};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::validation::{
    VerifiedPayload, key_id, verify_signature, verify_signature_with_key,
};

const MAX_KEY_SET_BYTES: usize = 64 * 1024;
/// A cached key set older than this is refetched.
const KEYS_FRESH_FOR: chrono::Duration = chrono::Duration::hours(1);
/// How long a cached key set is still used while the other system cannot be reached.
const KEYS_CACHED_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const REFETCH_INTERVAL: Duration = Duration::from_secs(60);
const FAILED_FETCH_RETRY_INTERVAL: Duration = Duration::from_secs(10);
/// Longer than a fetch can take, so an abandoned one does not hold up the next for long.
const MAX_FETCH_DURATION: Duration = Duration::from_secs(12);
const FETCH_POLL_INTERVAL: Duration = Duration::from_millis(100);
const REDIS_TIMEOUT: Duration = Duration::from_secs(2);

/// Signs `id_token`s, client assertions and deep linking messages. Built once at startup.
pub struct LtiSigner {
    encoding_key: EncodingKey,
    header: Header,
    public_keys: JwkSet,
}

impl LtiSigner {
    /// Parses the configured keys, so a bad key stops the server from starting.
    pub fn from_config(config: &LtiConfiguration) -> LtiResult<Self> {
        let pem = config.rsa_private_key.as_ref().ok_or_else(|| {
            configuration_error(
                "LTI_RSA_PRIVATE_PEM must be defined when LTI is enabled",
                None,
            )
        })?;
        let unusable = |err: jsonwebtoken::errors::Error| {
            configuration_error("LTI_RSA_PRIVATE_PEM is not an RSA private key", Some(err))
        };
        let encoding_key =
            EncodingKey::from_rsa_pem(pem.expose_secret().as_bytes()).map_err(unusable)?;
        let current = Jwk::from_encoding_key(&encoding_key, Algorithm::RS256)
            .and_then(with_thumbprint_kid)
            .map_err(unusable)?;
        let mut header = Header::new(Algorithm::RS256);
        header.kid = current.common.key_id.clone();

        let mut keys = vec![current];
        if let Some(pem) = &config.rsa_previous_public_key {
            let previous = rsa_public_key_from_pem(pem)
                .and_then(with_thumbprint_kid)
                .map_err(|err| {
                    configuration_error(
                        "LTI_RSA_PREVIOUS_PUBLIC_PEM is not an RSA public key",
                        Some(err),
                    )
                })?;
            keys.push(previous);
        }
        Ok(Self {
            encoding_key,
            header,
            public_keys: JwkSet { keys },
        })
    }

    /// An RS256 JWT of `claims` with the current key's `kid`.
    pub fn sign<T: Serialize>(&self, claims: &T) -> LtiResult<SecretString> {
        jsonwebtoken::encode(&self.header, claims, &self.encoding_key)
            .map(SecretString::from)
            .map_err(|err| configuration_error("Signing an LTI message failed", Some(err)))
    }

    /// Checks that we signed the token, and nothing else. Returns the payload.
    pub fn verify(&self, token: &SecretString) -> Result<VerifiedPayload, LtiErrorCode> {
        verify_signature(token, &self.public_keys)
    }

    /// The public keys to publish: the current one and, during a rotation, the previous one.
    pub fn public_keys(&self) -> JwkSet {
        self.public_keys.clone()
    }
}

/// Parses an RSA public key in PEM, PKCS #1 or SPKI. The result has no `kid`.
pub fn rsa_public_key_from_pem(pem: &str) -> jsonwebtoken::errors::Result<Jwk> {
    let key = DecodingKey::from_rsa_pem(pem.as_bytes())?;
    let mut jwk = Jwk::from_decoding_key(&key, Some(Algorithm::RS256))?;
    jwk.common.public_key_use = Some(PublicKeyUse::Signature);
    Ok(jwk)
}

fn with_thumbprint_kid(mut jwk: Jwk) -> jsonwebtoken::errors::Result<Jwk> {
    jwk.common.public_key_use = Some(PublicKeyUse::Signature);
    jwk.common.key_id = Some(jwk.thumbprint(ThumbprintHash::SHA256)?);
    Ok(jwk)
}

#[track_caller]
fn configuration_error(message: &str, source: Option<jsonwebtoken::errors::Error>) -> LtiError {
    LtiError::new(
        LtiErrorType::Configuration,
        message,
        source.map(anyhow::Error::from),
    )
}

/// Where a registration's public keys come from. A pasted PEM wins over the URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RegistrationKeys {
    pub registration_id: Uuid,
    pub jwks_url: Option<String>,
    pub public_key_pem: Option<String>,
}

impl From<&LtiPlatformRegistration> for RegistrationKeys {
    fn from(platform: &LtiPlatformRegistration) -> Self {
        Self {
            registration_id: platform.id,
            jwks_url: platform.jwks_url.clone(),
            public_key_pem: platform.public_key_pem.clone(),
        }
    }
}

impl From<&LtiToolRegistration> for RegistrationKeys {
    fn from(tool: &LtiToolRegistration) -> Self {
        Self {
            registration_id: tool.id,
            jwks_url: tool.jwks_url.clone(),
            public_key_pem: tool.public_key_pem.clone(),
        }
    }
}

/// Fetches and caches other systems' key sets.
pub struct JwksClient {
    cache: Cache,
    allowed_targets: AllowedTargets,
}

#[derive(Serialize, Deserialize)]
struct CachedKeys {
    fetched_at: DateTime<Utc>,
    keys: JwkSet,
}

/// The Redis keys of one registration's key set. They contain the URL, so changing it takes effect
/// at once.
struct CacheKeys {
    key_set: String,
    /// Exists while a fetch runs ([`FETCHING`]) and until the next one is allowed ([`FETCHED`]).
    fetch: String,
}

/// The key set's URL and where it is cached.
fn source(registration: &RegistrationKeys) -> Result<(&str, CacheKeys), LtiErrorCode> {
    let url = registration
        .jwks_url
        .as_deref()
        .ok_or(LtiErrorCode::KeySetUnreachable)?;
    let cache_keys = CacheKeys {
        key_set: format!("lti:jwks:{}:{url}", registration.registration_id),
        fetch: format!("lti:jwks-fetch:{}:{url}", registration.registration_id),
    };
    Ok((url, cache_keys))
}

const FETCHING: &str = "fetching";
const FETCHED: &str = "fetched";

impl JwksClient {
    /// A client that shares fetched key sets through `cache`. `allowed_targets` guards the key set URLs,
    /// which other people have typed.
    pub fn new(cache: Cache, allowed_targets: AllowedTargets) -> Self {
        Self {
            cache,
            allowed_targets,
        }
    }

    /// Checks that the registration's system signed the token, and nothing else. Returns the payload.
    /// A pasted key needs no `kid` and is the only one tried; a key set needs one.
    pub(crate) async fn verify(
        &self,
        registration: &RegistrationKeys,
        token: &SecretString,
    ) -> Result<VerifiedPayload, LtiErrorCode> {
        if let Some(pem) = &registration.public_key_pem {
            let key = rsa_public_key_from_pem(pem).map_err(|err| {
                self.log_failure(registration, &err);
                LtiErrorCode::KeySetUnreachable
            })?;
            return verify_signature_with_key(token, &key);
        }
        let keys = self.keys_for(registration, &key_id(token)?).await?;
        let payload = verify_signature(token, &keys);
        if payload != Err(LtiErrorCode::BadSignature) {
            return payload;
        }
        // Some systems put a new key under the `kid` of the old one.
        match self.newer_keys(registration, &keys).await {
            Some(newer) => verify_signature(token, &newer),
            None => payload,
        }
    }

    /// The registration's key set, which always has a key for `kid`. Refetched when it lacks
    /// `kid`, at most once a minute per registration.
    async fn keys_for(
        &self,
        registration: &RegistrationKeys,
        kid: &str,
    ) -> Result<JwkSet, LtiErrorCode> {
        let (url, cache_keys) = source(registration)?;
        let mut cached = self.cached_keys(&cache_keys).await;
        if let Some(cached) = &cached
            && Utc::now() - cached.fetched_at < KEYS_FRESH_FOR
            && cached.keys.find(kid).is_some()
        {
            return Ok(cached.keys.clone());
        }

        let is_fetcher = self
            .claim_fetch(&cache_keys)
            .await
            .map_err(|err| self.redis_failure(registration, &err))?;
        let mut is_fetch_failed = false;
        if is_fetcher {
            match self.fetch(url, &cache_keys).await {
                Ok(fetched) => cached = Some(fetched),
                Err(err) => {
                    self.log_failure(registration, &err);
                    is_fetch_failed = true;
                }
            }
        } else if !cached.as_ref().is_some_and(|c| c.keys.find(kid).is_some()) {
            // Another request may be fetching the key this one needs.
            self.wait_for_fetch(&cache_keys)
                .await
                .map_err(|err| self.redis_failure(registration, &err))?;
            cached = self.cached_keys(&cache_keys).await;
        }

        match cached {
            Some(cached) if cached.keys.find(kid).is_some() => Ok(cached.keys),
            Some(_) if !is_fetch_failed => Err(LtiErrorCode::UnknownKey),
            _ => Err(LtiErrorCode::KeySetUnreachable),
        }
    }

    /// The key set if it differs from `tried`, refetched unless that was done in the last minute.
    async fn newer_keys(&self, registration: &RegistrationKeys, tried: &JwkSet) -> Option<JwkSet> {
        let (url, cache_keys) = source(registration).ok()?;
        let newer = async {
            if self.claim_fetch(&cache_keys).await? {
                return self.fetch(url, &cache_keys).await.map(Some);
            }
            self.wait_for_fetch(&cache_keys).await?;
            Ok(self.cached_keys(&cache_keys).await)
        };
        let newer = newer
            .await
            .inspect_err(|err: &UtilError| self.log_failure(registration, err))
            .ok()??;
        (newer.keys != *tried).then_some(newer.keys)
    }

    async fn cached_keys(&self, cache_keys: &CacheKeys) -> Option<CachedKeys> {
        self.cache.get_json(cache_keys.key_set.as_str()).await
    }

    /// Whether this request is the one to fetch now. An error if Redis is unreachable: without it
    /// nothing would limit the fetches that forged `kid`s cause.
    async fn claim_fetch(&self, cache_keys: &CacheKeys) -> Result<bool, UtilError> {
        let mut pipeline = redis::pipe();
        pipeline
            .cmd("SET")
            .arg(&cache_keys.fetch)
            .arg(FETCHING)
            .arg("NX")
            .arg("EX")
            .arg(MAX_FETCH_DURATION.as_secs());
        let (reply,): (Option<String>,) = self.cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
        Ok(reply.is_some())
    }

    /// Fetches and caches the key set, then sets when the next fetch is allowed.
    async fn fetch(&self, url: &str, cache_keys: &CacheKeys) -> Result<CachedKeys, UtilError> {
        let fetched = self.fetch_key_set(url).await;
        if let Ok(fetched) = &fetched {
            self.cache
                .cache_json(cache_keys.key_set.as_str(), fetched, KEYS_CACHED_FOR)
                .await;
        }
        let next_fetch_in = match fetched {
            Ok(_) => REFETCH_INTERVAL,
            Err(_) => FAILED_FETCH_RETRY_INTERVAL,
        };
        let mut pipeline = redis::pipe();
        pipeline
            .set_ex(&cache_keys.fetch, FETCHED, next_fetch_in.as_secs())
            .ignore();
        // On failure the claim still expires by itself.
        if let Err(err) = self
            .cache
            .run_pipeline::<()>(&pipeline, REDIS_TIMEOUT)
            .await
        {
            tracing::warn!("Limiting the next LTI key set fetch failed: {err}");
        }
        fetched
    }

    async fn fetch_key_set(&self, url: &str) -> Result<CachedKeys, UtilError> {
        let url = Url::parse(url)?;
        let keys = get_json(&url, MAX_KEY_SET_BYTES, self.allowed_targets).await?;
        Ok(CachedKeys {
            fetched_at: Utc::now(),
            keys,
        })
    }

    /// Returns once no other request is fetching the key set.
    async fn wait_for_fetch(&self, cache_keys: &CacheKeys) -> Result<(), UtilError> {
        let wait = async {
            loop {
                let mut pipeline = redis::pipe();
                pipeline.get(&cache_keys.fetch);
                let (state,): (Option<String>,) =
                    self.cache.run_pipeline(&pipeline, REDIS_TIMEOUT).await?;
                if state.as_deref() != Some(FETCHING) {
                    return Ok(());
                }
                tokio::time::sleep(FETCH_POLL_INTERVAL).await;
            }
        };
        tokio::time::timeout(MAX_FETCH_DURATION, wait)
            .await
            .map_err(as_util_error(
                UtilErrorType::Unavailable,
                "Waiting for another fetch of the key set timed out",
            ))?
    }

    fn log_failure(&self, registration: &RegistrationKeys, err: &dyn std::error::Error) {
        tracing::warn!(
            registration_id = %registration.registration_id,
            "Getting the keys of an LTI registration failed: {err}"
        );
    }

    fn redis_failure(&self, registration: &RegistrationKeys, err: &UtilError) -> LtiErrorCode {
        self.log_failure(registration, err);
        LtiErrorCode::InternalError
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use headless_lms_base::config::DEVELOPMENT_LTI_RSA_PRIVATE_PEM;
    use jsonwebtoken::{Validation, decode, decode_header};
    use mockito::{Mock, ServerGuard};
    use secrecy::SecretString;
    use serde_json::{Value, json};

    /// A key pair's public half that is not the development key's.
    const OTHER_PUBLIC_PEM: &str = include_str!("keys_test_public_key.pem");

    fn signer() -> LtiSigner {
        LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap()
    }

    fn verify(token: &str, keys: &JwkSet) -> jsonwebtoken::errors::Result<Value> {
        let kid = decode_header(token)?.kid.unwrap();
        let key = DecodingKey::from_jwk(keys.find(&kid).unwrap())?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&["tool"]);
        Ok(decode::<Value>(token, &key, &validation)?.claims)
    }

    fn claims() -> Value {
        json!({ "sub": "learner", "aud": "tool", "exp": Utc::now().timestamp() + 60 })
    }

    #[test]
    fn a_signed_message_verifies_against_the_published_keys() {
        let signer = signer();
        let claims = claims();
        let token = signer.sign(&claims).unwrap();
        assert_eq!(
            decode_header(token.expose_secret()).unwrap().alg,
            Algorithm::RS256
        );
        assert_eq!(
            verify(token.expose_secret(), &signer.public_keys()).unwrap(),
            claims
        );
        assert_eq!(signer.verify(&token).unwrap().into_value(), claims);
    }

    #[test]
    fn published_keys_have_every_field_and_nothing_private() {
        let keys = serde_json::to_value(signer().public_keys()).unwrap();
        let key = keys["keys"][0].as_object().unwrap();
        let mut fields: Vec<_> = key.keys().map(String::as_str).collect();
        fields.sort_unstable();
        assert_eq!(fields, ["alg", "e", "kid", "kty", "n", "use"]);
        assert_eq!((&key["alg"], &key["use"]), (&json!("RS256"), &json!("sig")));
    }

    #[test]
    fn a_rotation_publishes_the_previous_key_after_the_current_one() {
        let mut config = LtiConfiguration::mock_conf();
        config.rsa_previous_public_key = Some(OTHER_PUBLIC_PEM.to_string());
        let rotated = LtiSigner::from_config(&config).unwrap().public_keys().keys;
        assert_eq!(rotated.len(), 2);
        assert_eq!(rotated[0], signer().public_keys().keys[0]);
        assert_ne!(rotated[0].common.key_id, rotated[1].common.key_id);
        assert_eq!(
            rotated[1].common.public_key_use,
            Some(PublicKeyUse::Signature)
        );
    }

    #[test]
    fn unusable_keys_are_configuration_errors() {
        let mut configs = vec![LtiConfiguration::mock_conf(); 4];
        configs[0].rsa_private_key = None;
        configs[1].rsa_private_key = Some(SecretString::from("not a key"));
        configs[2].rsa_private_key = Some(SecretString::from(OTHER_PUBLIC_PEM));
        configs[3].rsa_previous_public_key = Some("not a key".to_string());
        for (i, config) in configs.iter().enumerate() {
            let error = LtiSigner::from_config(config).err().unwrap();
            assert_eq!(error.error_type(), &LtiErrorType::Configuration, "{i}");
        }
    }

    fn registration(jwks_url: Option<String>, public_key_pem: Option<&str>) -> RegistrationKeys {
        RegistrationKeys {
            registration_id: Uuid::new_v4(),
            jwks_url,
            public_key_pem: public_key_pem.map(str::to_string),
        }
    }

    /// Never connects.
    fn client_without_redis() -> JwksClient {
        let cache = Cache::new("redis://127.0.0.1:1").unwrap();
        JwksClient::new(cache, AllowedTargets::AlsoLocal)
    }

    async fn client_with_redis() -> JwksClient {
        let url = std::env::var("REDIS_URL").expect("these tests need REDIS_URL");
        let cache = Cache::new(&url).unwrap();
        for _ in 0..50 {
            if cache.initial_connection_successful() {
                return JwksClient::new(cache, AllowedTargets::AlsoLocal);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("REDIS_URL is set but Redis does not answer");
    }

    async fn serve_keys(server: &mut ServerGuard, keys: &JwkSet, times: usize) -> Mock {
        server
            .mock("GET", "/jwks.json")
            .with_body(serde_json::to_string(keys).unwrap())
            .expect(times)
            .create_async()
            .await
    }

    fn jwks_url(server: &ServerGuard) -> Option<String> {
        Some(format!("{}/jwks.json", server.url()))
    }

    fn kid_of(keys: &JwkSet) -> String {
        keys.keys[0].common.key_id.clone().unwrap()
    }

    #[tokio::test]
    async fn a_pasted_pem_needs_no_kid_and_wins_over_the_url() {
        let client = client_without_redis();
        let url = Some("http://127.0.0.1:1/".to_string());
        let key = EncodingKey::from_rsa_pem(DEVELOPMENT_LTI_RSA_PRIVATE_PEM.as_bytes()).unwrap();
        let token = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims(), &key);
        let token = SecretString::from(token.unwrap());
        let verified = async |pem: &str| {
            let pasted = registration(url.clone(), Some(pem));
            client.verify(&pasted, &token).await
        };

        assert_eq!(
            verified(OTHER_PUBLIC_PEM).await,
            Err(LtiErrorCode::BadSignature)
        );
        assert_eq!(
            verified("not a key").await,
            Err(LtiErrorCode::KeySetUnreachable)
        );
    }

    /// The other system has replaced its key and kept the `kid`.
    #[tokio::test]
    async fn a_failed_signature_refetches_the_keys_within_the_limit() {
        let client = client_with_redis().await;
        let token = signer().sign(&claims()).unwrap();
        let current = signer().public_keys();
        let mut old_key = rsa_public_key_from_pem(OTHER_PUBLIC_PEM).unwrap();
        old_key.common.key_id = Some(kid_of(&current));
        let old = JwkSet {
            keys: vec![old_key],
        };
        let mut server = mockito::Server::new_async().await;
        let mock = serve_keys(&mut server, &old, 1).await;
        let registration = registration(jwks_url(&server), None);
        for _ in 0..3 {
            assert_eq!(
                client.verify(&registration, &token).await,
                Err(LtiErrorCode::BadSignature)
            );
        }
        mock.assert_async().await;

        server.reset();
        let mock = serve_keys(&mut server, &current, 1).await;
        let url = registration.jwks_url.as_deref().unwrap();
        let fetch_key = format!("lti:jwks-fetch:{}:{url}", registration.registration_id);
        assert!(client.cache.invalidate(fetch_key).await);
        let (first, second) = tokio::join!(
            client.verify(&registration, &token),
            client.verify(&registration, &token),
        );
        assert!(first.is_ok() && second.is_ok());
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn a_registration_without_keys_or_redis_fails() {
        let client = client_without_redis();
        assert_eq!(
            client.keys_for(&registration(None, None), "kid").await,
            Err(LtiErrorCode::KeySetUnreachable)
        );
        let url = Some("http://127.0.0.1:1/".to_string());
        assert_eq!(
            client.keys_for(&registration(url, None), "kid").await,
            Err(LtiErrorCode::InternalError)
        );
    }

    #[tokio::test]
    async fn simultaneous_launches_share_one_fetch() {
        let client = client_with_redis().await;
        let keys = signer().public_keys();
        let kid = kid_of(&keys);
        let mut server = mockito::Server::new_async().await;
        let mock = serve_keys(&mut server, &keys, 1).await;
        let registration = registration(jwks_url(&server), None);
        let (first, second, third) = tokio::join!(
            client.keys_for(&registration, &kid),
            client.keys_for(&registration, &kid),
            client.keys_for(&registration, &kid),
        );
        for result in [first, second, third] {
            assert_eq!(result.as_ref(), Ok(&keys));
        }
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn an_unknown_kid_refetches_once_the_interval_has_passed() {
        let client = client_with_redis().await;
        let old = signer().public_keys();
        let mut server = mockito::Server::new_async().await;
        let mock = serve_keys(&mut server, &old, 1).await;
        let registration = registration(jwks_url(&server), None);
        assert!(client.keys_for(&registration, &kid_of(&old)).await.is_ok());
        for _ in 0..3 {
            assert_eq!(
                client.keys_for(&registration, "forged").await,
                Err(LtiErrorCode::UnknownKey)
            );
        }
        mock.assert_async().await;

        let new_key = with_thumbprint_kid(rsa_public_key_from_pem(OTHER_PUBLIC_PEM).unwrap());
        let new = JwkSet {
            keys: vec![new_key.unwrap()],
        };
        server.reset();
        let mock = serve_keys(&mut server, &new, 1).await;
        let url = registration.jwks_url.as_deref().unwrap();
        let fetch_key = format!("lti:jwks-fetch:{}:{url}", registration.registration_id);
        assert!(client.cache.invalidate(fetch_key).await);
        assert_eq!(client.keys_for(&registration, &kid_of(&new)).await, Ok(new));
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn stale_keys_are_used_while_the_other_system_is_down() {
        let client = client_with_redis().await;
        let mut server = mockito::Server::new_async().await;
        let down = server
            .mock("GET", "/jwks.json")
            .with_status(503)
            .expect(1)
            .create_async()
            .await;
        let registration = registration(jwks_url(&server), None);
        let url = registration.jwks_url.as_deref().unwrap();
        let keys = signer().public_keys();
        let stale = CachedKeys {
            fetched_at: Utc::now() - KEYS_FRESH_FOR * 2,
            keys: keys.clone(),
        };
        let key_set_key = format!("lti:jwks:{}:{url}", registration.registration_id);
        let cached_for = Duration::from_secs(60);
        assert!(
            client
                .cache
                .cache_json(key_set_key, &stale, cached_for)
                .await
        );

        for _ in 0..2 {
            let found = client.keys_for(&registration, &kid_of(&keys)).await;
            assert_eq!(found.as_ref(), Ok(&keys));
        }
        down.assert_async().await;
    }

    #[tokio::test]
    async fn an_unreachable_key_set_is_reported_and_not_retried_at_once() {
        let client = client_with_redis().await;
        let mut server = mockito::Server::new_async().await;
        let broken = server
            .mock("GET", "/jwks.json")
            .with_body("<html>")
            .expect(1)
            .create_async()
            .await;
        let registration = registration(jwks_url(&server), None);
        for _ in 0..2 {
            assert_eq!(
                client.keys_for(&registration, "kid").await,
                Err(LtiErrorCode::KeySetUnreachable)
            );
        }
        broken.assert_async().await;
    }
}
