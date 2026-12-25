//! Platforms that launch this app, shared by all organizations. Unique on (issuer, client id).

use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;

use super::{LtiRegistrationState, lti_platform_resource_links};
use crate::prelude::*;

/// A platform and what it takes to trust its launches and call its services.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformRegistration {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub name: String,
    pub state: LtiRegistrationState,
    /// This and the next three are all `None` until a dynamic registration has finished.
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub auth_login_url: Option<String>,
    pub auth_token_url: Option<String>,
    /// The `aud` of client assertions, when it is not `auth_token_url`.
    pub token_audience: Option<String>,
    pub jwks_url: Option<String>,
    /// Wins over `jwks_url`.
    pub public_key_pem: Option<String>,
    /// Origins that count as the platform besides those of its addresses.
    pub extra_origins: Vec<String>,
    /// Only for the queries of this module.
    #[serde(skip)]
    pub registration_link_digest: Option<Vec<u8>>,
    #[serde(skip)]
    pub registration_link_expires_at: Option<DateTime<Utc>>,
}

/// What an admin or the platform decides, also as a request body. Never the state: a body must not be able
/// to activate anything. An active registration needs the endpoints and a key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewLtiPlatformRegistration {
    pub name: String,
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub auth_login_url: Option<String>,
    pub auth_token_url: Option<String>,
    pub token_audience: Option<String>,
    /// An admin gives exactly one of this and `public_key_pem`.
    pub jwks_url: Option<String>,
    pub public_key_pem: Option<String>,
    /// Origins that count as the platform besides those of its addresses.
    #[serde(default)]
    pub extra_origins: Vec<String>,
}

impl From<LtiPlatformRegistration> for NewLtiPlatformRegistration {
    fn from(registration: LtiPlatformRegistration) -> Self {
        Self {
            name: registration.name,
            issuer: registration.issuer,
            client_id: registration.client_id,
            auth_login_url: registration.auth_login_url,
            auth_token_url: registration.auth_token_url,
            token_audience: registration.token_audience,
            jwks_url: registration.jwks_url,
            public_key_pem: registration.public_key_pem,
            extra_origins: registration.extra_origins,
        }
    }
}

/// The part of a registration that a dynamic registration fills in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformEndpoints {
    pub issuer: String,
    pub client_id: String,
    pub auth_login_url: String,
    pub auth_token_url: String,
}

impl LtiPlatformRegistration {
    /// The endpoints, or an error while the registration waits for the platform. An active
    /// registration always has them.
    pub fn endpoints(&self) -> ModelResult<PlatformEndpoints> {
        match (
            &self.issuer,
            &self.client_id,
            &self.auth_login_url,
            &self.auth_token_url,
        ) {
            (Some(issuer), Some(client_id), Some(auth_login_url), Some(auth_token_url)) => {
                Ok(PlatformEndpoints {
                    issuer: issuer.clone(),
                    client_id: client_id.clone(),
                    auth_login_url: auth_login_url.clone(),
                    auth_token_url: auth_token_url.clone(),
                })
            }
            _ => Err(model_err!(
                PreconditionFailed,
                "The platform registration is not finished".to_string()
            )),
        }
    }
}

/// Adds a platform. Fails with a constraint violation if the issuer and client id are registered already.
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    state: LtiRegistrationState,
    new: &NewLtiPlatformRegistration,
) -> ModelResult<LtiPlatformRegistration> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
INSERT INTO lti_platform_registrations (
    id,
    name,
    state,
    issuer,
    client_id,
    auth_login_url,
    auth_token_url,
    token_audience,
    jwks_url,
    public_key_pem,
    extra_origins
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
RETURNING *
        "#,
        pkey_policy.into_uuid(),
        new.name,
        state as LtiRegistrationState,
        new.issuer,
        new.client_id,
        new.auth_login_url,
        new.auth_token_url,
        new.token_audience,
        new.jwks_url,
        new.public_key_pem,
        &new.extra_origins
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Replaces every field but the state, and cancels the registration link. `None` if the row is gone or
/// its `updated_at` is no longer `shown`.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    shown: DateTime<Utc>,
    new: &NewLtiPlatformRegistration,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let mut tx = conn.begin().await?;
    let site_changes = sqlx::query_scalar!(
        r#"
SELECT (issuer, auth_login_url, auth_token_url, extra_origins) IS DISTINCT FROM ($3::text, $4::text, $5::text, $6::text []) AS "site_changes!"
FROM lti_platform_registrations
WHERE id = $1
  AND updated_at = $2
  AND deleted_at IS NULL
FOR NO KEY UPDATE
        "#,
        id,
        shown,
        new.issuer.as_deref(),
        new.auth_login_url.as_deref(),
        new.auth_token_url.as_deref(),
        &new.extra_origins
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(site_changes) = site_changes else {
        tx.rollback().await?;
        return Ok(None);
    };
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
UPDATE lti_platform_registrations
SET name = $2,
  issuer = $3,
  client_id = $4,
  auth_login_url = $5,
  auth_token_url = $6,
  token_audience = $7,
  jwks_url = $8,
  public_key_pem = $9,
  extra_origins = $10,
  registration_link_digest = NULL,
  registration_link_expires_at = NULL
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        new.name,
        new.issuer,
        new.client_id,
        new.auth_login_url,
        new.auth_token_url,
        new.token_audience,
        new.jwks_url,
        new.public_key_pem,
        &new.extra_origins
    )
    .fetch_one(&mut *tx)
    .await?;
    if site_changes {
        lti_platform_resource_links::recheck_line_items_on_another_site(&mut tx, id).await?;
    }
    tx.commit().await?;
    Ok(Some(res))
}

/// The registration in any state. An error if there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiPlatformRegistration> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
SELECT *
FROM lti_platform_registrations
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// In any state: the caller must refuse a registration that is not active.
pub async fn get_by_issuer_and_client_id(
    conn: &mut PgConnection,
    issuer: &str,
    client_id: &str,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
SELECT *
FROM lti_platform_registrations
WHERE issuer = $1
  AND client_id = $2
  AND deleted_at IS NULL
        "#,
        issuer,
        client_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The registrations in any state, by name.
pub async fn get_all(conn: &mut PgConnection) -> ModelResult<Vec<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
SELECT *
FROM lti_platform_registrations
WHERE deleted_at IS NULL
ORDER BY name, id
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Whatever version the row is now. Use [`activate`] to activate: an admin approves what they saw.
pub async fn set_state(
    conn: &mut PgConnection,
    id: Uuid,
    state: LtiRegistrationState,
) -> ModelResult<LtiPlatformRegistration> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
UPDATE lti_platform_registrations
SET state = $2
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        state as LtiRegistrationState
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Activates the row only as it was at `shown`; `None` if it is gone or has changed.
pub async fn activate(
    conn: &mut PgConnection,
    id: Uuid,
    shown: DateTime<Utc>,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
UPDATE lti_platform_registrations
SET state = 'active'
WHERE id = $1
  AND updated_at = $2
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        shown
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

fn link_digest(token: &SecretString) -> Vec<u8> {
    Sha256::digest(token.expose_secret().as_bytes()).to_vec()
}

/// Lets whoever has the token fill in the draft, in place of an earlier token. `None` if the
/// registration is finished or gone.
pub async fn set_registration_link(
    conn: &mut PgConnection,
    id: Uuid,
    token: &SecretString,
    expires_at: DateTime<Utc>,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
UPDATE lti_platform_registrations
SET registration_link_digest = $2,
  registration_link_expires_at = $3
WHERE id = $1
  AND state = 'pending'
  AND issuer IS NULL
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        link_digest(token),
        expires_at
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The draft that the token may fill in now.
pub async fn get_by_registration_link(
    conn: &mut PgConnection,
    token: &SecretString,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
SELECT *
FROM lti_platform_registrations
WHERE registration_link_digest = $1
  AND registration_link_expires_at > now()
  AND state = 'pending'
  AND deleted_at IS NULL
        "#,
        link_digest(token)
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// As [`get_by_registration_link`], and the token never works again. Of several uses at once, one gets
/// the draft.
pub async fn spend_registration_link(
    conn: &mut PgConnection,
    token: &SecretString,
) -> ModelResult<Option<LtiPlatformRegistration>> {
    let res = sqlx::query_as!(
        LtiPlatformRegistration,
        r#"
UPDATE lti_platform_registrations
SET registration_link_digest = NULL,
  registration_link_expires_at = NULL
WHERE registration_link_digest = $1
  AND registration_link_expires_at > now()
  AND state = 'pending'
  AND deleted_at IS NULL
RETURNING *
        "#,
        link_digest(token)
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Deletes the platform: its launches are refused from now on, and it gets no more scores. Does nothing if
/// it is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_platform_registrations
SET deleted_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Moves the platform's token endpoint, and the other origins that belong to its site.
///
/// Only for test setup: [`update`] also gets the line items checked again.
pub async fn set_site_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    auth_token_url: &str,
    extra_origins: &[String],
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_registrations
SET auth_token_url = $2,
  extra_origins = $3
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id,
        auth_token_url,
        extra_origins
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    async fn insert_draft(conn: &mut PgConnection) -> LtiPlatformRegistration {
        let draft = NewLtiPlatformRegistration {
            name: "Draft".to_string(),
            ..Default::default()
        };
        insert(
            conn,
            PKeyPolicy::Generate,
            LtiRegistrationState::Pending,
            &draft,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn issuer_and_client_id_are_unique_together() {
        insert_data!(:tx, user: _user);
        let first = insert_lti_platform_registration(tx.as_mut()).await;
        let endpoints = first.endpoints().unwrap();
        let active = LtiRegistrationState::Active;
        let mut new: NewLtiPlatformRegistration = first.clone().into();
        new.client_id = Some("another client".to_string());
        let second = insert(tx.as_mut(), PKeyPolicy::Generate, active, &new)
            .await
            .unwrap();
        for (client_id, id) in [
            (endpoints.client_id.as_str(), first.id),
            ("another client", second.id),
        ] {
            let found = get_by_issuer_and_client_id(tx.as_mut(), &endpoints.issuer, client_id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(found.id, id);
        }

        new.client_id = Some(endpoints.client_id);
        let mut savepoint = tx.begin().await;
        let err = insert(savepoint.as_mut(), PKeyPolicy::Generate, active, &new)
            .await
            .unwrap_err();
        assert!(matches!(
            err.error_type(),
            ModelErrorType::DatabaseConstraint { constraint, .. }
                if constraint == "lti_platform_registrations_issuer_client_id"
        ));
        savepoint.rollback().await;

        delete(tx.as_mut(), first.id).await.unwrap();
        insert(tx.as_mut(), PKeyPolicy::Generate, active, &new)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn several_drafts_may_wait_but_none_can_be_active() {
        insert_data!(:tx, user: _user);
        insert_draft(tx.as_mut()).await;
        let second = insert_draft(tx.as_mut()).await;
        assert!(second.endpoints().is_err());
        assert!(
            activate(tx.as_mut(), second.id, second.updated_at)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn only_the_shown_version_is_edited_or_activated_but_any_is_deactivated() {
        insert_data!(:tx, user: _user);
        let conn = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await;
        let (id, now) = (registration.id, registration.updated_at);
        let inactive = set_state(conn, id, LtiRegistrationState::Inactive)
            .await
            .unwrap();
        assert_eq!(inactive.state, LtiRegistrationState::Inactive);
        assert_eq!(inactive.client_id, registration.client_id);

        let mut renamed: NewLtiPlatformRegistration = registration.into();
        renamed.name = "Renamed".to_string();
        let earlier = now - chrono::Duration::seconds(1);
        assert_eq!(update(conn, id, earlier, &renamed).await.unwrap(), None);
        assert_eq!(activate(conn, id, earlier).await.unwrap(), None);
        let edited = update(conn, id, now, &renamed).await.unwrap().unwrap();
        assert_eq!(edited.name, "Renamed");
        assert_eq!(edited.state, LtiRegistrationState::Inactive);
        let active = activate(conn, id, now).await.unwrap().unwrap();
        assert_eq!(active.state, LtiRegistrationState::Active);

        delete(conn, id).await.unwrap();
        assert_eq!(update(conn, id, now, &renamed).await.unwrap(), None);
        assert_eq!(activate(conn, id, now).await.unwrap(), None);
        assert!(
            set_state(conn, id, LtiRegistrationState::Inactive)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_registration_link_works_once_until_it_expires_or_the_draft_changes() {
        insert_data!(:tx, user: _user);
        let conn = tx.as_mut();
        let draft = insert_draft(conn).await;
        let id = draft.id;
        let [first, second] = ["first", "second"].map(SecretString::from);
        let soon = Utc::now() + chrono::Duration::hours(1);
        let is_usable = async |conn: &mut PgConnection, token: &SecretString| {
            let found = get_by_registration_link(conn, token).await.unwrap();
            found.is_some()
        };

        set_registration_link(conn, id, &first, soon).await.unwrap();
        assert!(is_usable(conn, &first).await);
        set_registration_link(conn, id, &second, soon)
            .await
            .unwrap();
        assert!(!is_usable(conn, &first).await);
        let spent = spend_registration_link(conn, &second).await.unwrap();
        assert_eq!(spent.unwrap().id, id);
        assert_eq!(spend_registration_link(conn, &second).await.unwrap(), None);

        set_registration_link(conn, id, &first, Utc::now() - chrono::Duration::hours(1))
            .await
            .unwrap();
        assert!(!is_usable(conn, &first).await);
        assert_eq!(spend_registration_link(conn, &first).await.unwrap(), None);

        set_registration_link(conn, id, &first, soon).await.unwrap();
        update(conn, id, draft.updated_at, &draft.into())
            .await
            .unwrap()
            .unwrap();
        assert!(!is_usable(conn, &first).await);

        set_registration_link(conn, id, &first, soon).await.unwrap();
        delete(conn, id).await.unwrap();
        assert!(!is_usable(conn, &first).await);
        let finished = insert_lti_platform_registration(conn).await.id;
        for id in [id, finished] {
            let link = set_registration_link(conn, id, &first, soon).await.unwrap();
            assert_eq!(link, None);
        }
    }
}
