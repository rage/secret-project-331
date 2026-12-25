//! Account linking: which account here a launch belongs to. A link is one to one within a platform
//! registration, made only when the learner confirms it, and never replaced silently.

use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_user_links::{self, LtiUserLink};
use headless_lms_models::lti::{
    LtiRegistrationState, LtiRole, lti_launches, lti_platform_link_users,
    lti_platform_registrations::{self, LtiPlatformRegistration},
    lti_score_changes::{self, ScoreChangeKind},
};
use headless_lms_models::{ModelError, ModelErrorType};
use headless_lms_utils::safe_fetch::AllowedTargets;
use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;
use sqlx::{Connection, PgConnection, PgTransaction};
use url::Url;
use uuid::Uuid;

use crate::audit::LaunchLog;
use crate::error::LtiResult;
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::roles::is_learner;
use crate::state::{LaunchContent, PendingLaunch};

/// The way back to the platform, on the platform's own site. A link to anywhere else would make this site
/// vouch for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReturnUrl(Url);

impl ReturnUrl {
    /// `None` if the URL is elsewhere. Kept in its parsed form, so that the browser reads it as it was checked.
    pub(crate) fn check(url: &str, registration: &LtiPlatformRegistration) -> Option<Self> {
        url_on_platform(url, registration).map(Self)
    }

    /// The address in its parsed form, safe to link to.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// The parsed URL if it is on the platform's own site: the origin of the registration's issuer or login
/// page, or one of its extra origins.
pub(crate) fn url_on_platform(url: &str, registration: &LtiPlatformRegistration) -> Option<Url> {
    let known = [
        registration.issuer.as_deref(),
        registration.auth_login_url.as_deref(),
    ];
    url_on_site_of(url, &with_extra_origins(&known, registration))
}

fn with_extra_origins<'a>(
    known: &[Option<&'a str>],
    registration: &'a LtiPlatformRegistration,
) -> Vec<Option<&'a str>> {
    let extra = registration.extra_origins.iter();
    let mut all = known.to_vec();
    all.extend(extra.map(|origin| Some(origin.as_str())));
    all
}

/// The parsed URL if the platform's access token may be sent there: the scheme, host and port of the
/// registration's issuer, login page, token endpoint or extra origins. HTTPS only, unless local targets
/// are allowed. The path is not checked, so these hosts must not serve other people's pages.
pub(crate) fn service_url_on_platform(
    url: &str,
    registration: &LtiPlatformRegistration,
    allowed_targets: AllowedTargets,
) -> Option<Url> {
    let known = [
        registration.issuer.as_deref(),
        registration.auth_login_url.as_deref(),
        registration.auth_token_url.as_deref(),
    ];
    url_on_site_of(url, &with_extra_origins(&known, registration))
        .filter(|url| url.scheme() == "https" || allowed_targets == AllowedTargets::AlsoLocal)
}

/// The parsed URL if it is a web address without user info on the origin of one of `known`.
fn url_on_site_of(url: &str, known: &[Option<&str>]) -> Option<Url> {
    let url = Url::parse(url).ok()?;
    let is_plain_web_url = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none();
    let is_on_site = known
        .iter()
        .filter_map(|known| Url::parse((*known)?).ok())
        .any(|known| known.origin() == url.origin());
    (is_plain_web_url && is_on_site).then_some(url)
}

/// The registration, or a refusal if it is not active any more.
pub(crate) async fn active_platform(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> LtiResult<LtiPlatformRegistration> {
    let registration = lti_platform_registrations::get_by_id(conn, registration_id)
        .await
        .optional()?
        .ok_or(LtiErrorCode::UnknownRegistration)?;
    require_active(&registration)?;
    Ok(registration)
}

pub(super) fn require_active(registration: &LtiPlatformRegistration) -> Result<(), LtiErrorCode> {
    match registration.state {
        LtiRegistrationState::Active => Ok(()),
        LtiRegistrationState::Pending | LtiRegistrationState::Inactive => {
            Err(LtiErrorCode::RegistrationInactive)
        }
    }
}

/// How a platform's user and an account here relate.
#[derive(Debug, Clone)]
pub enum LinkStanding {
    /// To each other.
    Linked(LtiUserLink),
    /// Neither is linked, so the learner may confirm a link.
    Unlinked,
    /// The platform's user belongs to another account.
    SubLinkedElsewhere,
    /// The account belongs to another of the platform's users.
    UserLinkedElsewhere,
}

async fn link_standing(
    conn: &mut PgConnection,
    registration_id: Uuid,
    sub: &SecretString,
    user_id: Uuid,
) -> LtiResult<LinkStanding> {
    let by_sub = lti_user_links::get_by_registration_and_sub(conn, registration_id, sub).await?;
    if let Some(link) = by_sub {
        return Ok(if link.user_id == user_id {
            LinkStanding::Linked(link)
        } else {
            LinkStanding::SubLinkedElsewhere
        });
    }
    let by_user =
        lti_user_links::get_by_registration_and_user(conn, registration_id, user_id).await?;
    Ok(match by_user {
        // Made by a request at the same moment, after the look by `sub`.
        Some(link) if link.sub.expose_secret() == sub.expose_secret() => LinkStanding::Linked(link),
        Some(_) => LinkStanding::UserLinkedElsewhere,
        None => LinkStanding::Unlinked,
    })
}

/// Stores the confirmed link. Call after [`link_standing`] said `Unlinked`. If either side was linked
/// in the meantime nothing is stored, and the answer is how they stand now.
pub async fn link(
    conn: &mut PgConnection,
    registration_id: Uuid,
    sub: &SecretString,
    user_id: Uuid,
) -> LtiResult<LinkStanding> {
    // Its own transaction, or a savepoint, because a constraint violation aborts it.
    let mut tx = conn.begin().await?;
    match lti_user_links::insert(&mut tx, registration_id, sub, user_id).await {
        Ok(link) => {
            tx.commit().await?;
            Ok(LinkStanding::Linked(link))
        }
        Err(error) if is_link_conflict(&error) => {
            tx.rollback().await?;
            link_standing(conn, registration_id, sub, user_id).await
        }
        Err(error) => Err(error.into()),
    }
}

fn is_link_conflict(error: &ModelError) -> bool {
    matches!(
        error.error_type(),
        ModelErrorType::DatabaseConstraint { constraint, .. }
            if constraint == lti_user_links::SUB_CONSTRAINT
                || constraint == lti_user_links::USER_CONSTRAINT
    )
}

/// Opens the launch for the account if the two are linked, or if the learner has confirmed the link and it
/// can be made. Any other standing changes nothing. Roll back on an error.
pub async fn open(
    tx: &mut PgTransaction<'_>,
    launch: &PendingLaunch,
    user_id: Uuid,
    is_confirmed: bool,
) -> LtiResult<LinkStanding> {
    let registration_id = launch.registration_id;
    let sub = launch.sub.as_ref().ok_or(LtiErrorCode::InvalidClaims)?;
    let sub = &sub.to_secret();
    let mut standing = link_standing(tx, registration_id, sub, user_id).await?;
    if is_confirmed && matches!(standing, LinkStanding::Unlinked) {
        standing = link(tx, registration_id, sub, user_id).await?;
    }
    let LinkStanding::Linked(link) = &standing else {
        return Ok(standing);
    };
    // First, because it locks the link: a launch never opens through one being removed.
    if !lti_user_links::mark_used(tx, link.id).await? {
        return Ok(LinkStanding::Unlinked);
    }
    if !lti_launches::set_user(tx, launch.launch_id, user_id).await? {
        return Err(LtiErrorCode::LaunchExpired.because("another account has opened this launch"));
    }
    match launch.content {
        LaunchContent::Open {
            target,
            resource_link_id,
            ..
        } => {
            // Makes the account eligible for an exam. Never enrolls.
            let is_learner = is_learner(&launch.roles);
            lti_platform_link_users::record(tx, resource_link_id, user_id, target, is_learner)
                .await?;
            let kind = ScoreChangeKind::Changed;
            lti_score_changes::link_changed(tx, resource_link_id, Some(user_id), kind).await?;
        }
        LaunchContent::Pick(_) => {}
    }
    Ok(standing)
}

/// Removes the user's link and logs who did it. Only an admin may remove one with exam history: the exam
/// could otherwise be repeated on another account.
pub async fn unlink(
    tx: &mut PgTransaction<'_>,
    link_id: Uuid,
    user_id: Uuid,
    unlinked_by: Uuid,
) -> LtiResult<()> {
    if unlinked_by == user_id {
        // Locked first, so that a launch in progress is either finished or finds the link gone.
        let link = lti_user_links::get_for_update(tx, link_id, user_id).await?;
        let registration_id = link.lti_platform_registration_id;
        if lti_user_links::has_exam_history(tx, registration_id, user_id).await? {
            return Err(LtiErrorCode::AccountConflict.into());
        }
    }
    let link = lti_user_links::unlink(tx, link_id, user_id, unlinked_by).await?;
    let detail = if unlinked_by == user_id {
        format!("account link {link_id} removed by its owner")
    } else {
        format!("account link {link_id} removed by admin {unlinked_by}")
    };
    // Not a launch: the row has neither a message type nor a target.
    let log = LaunchLog {
        registration_id: Some(link.lti_platform_registration_id),
        user_id: Some(user_id),
        detail: Some(detail),
        ..LaunchLog::new(LtiRole::Tool)
    };
    log.record_accepted(tx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use headless_lms_models::insert_data;
    use headless_lms_models::test_helper::*;

    use super::*;
    use crate::LtiTarget;
    use crate::protocol::claims::ClaimedIdentity;
    use crate::protocol::deep_linking::DeepLinkingSettings;
    use crate::protocol::roles::LtiClaimedRole;

    fn registration(issuer: &str, auth_login_url: &str) -> LtiPlatformRegistration {
        LtiPlatformRegistration {
            id: Uuid::new_v4(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            deleted_at: None,
            name: "Moodle".to_string(),
            state: LtiRegistrationState::Active,
            issuer: Some(issuer.to_string()),
            client_id: None,
            auth_login_url: Some(auth_login_url.to_string()),
            auth_token_url: None,
            token_audience: None,
            jwks_url: None,
            public_key_pem: None,
            extra_origins: Vec::new(),
            registration_link_digest: None,
            registration_link_expires_at: None,
        }
    }

    #[test]
    fn a_return_url_on_the_platforms_site_is_kept() {
        let moodle = registration(
            "https://moodle.example.com",
            "https://login.moodle.example.com:8443/auth",
        );
        for (url, expected) in [
            (
                "https://moodle.example.com/mod/lti/return.php?course=1&a=%2F",
                "https://moodle.example.com/mod/lti/return.php?course=1&a=%2F",
            ),
            (
                "https://MOODLE.example.com:443",
                "https://moodle.example.com/",
            ),
            (
                "https://login.moodle.example.com:8443/back",
                "https://login.moodle.example.com:8443/back",
            ),
        ] {
            let checked = ReturnUrl::check(url, &moodle).unwrap();
            assert_eq!(checked.as_str(), expected);
        }
    }

    #[test]
    fn any_other_return_url_is_dropped() {
        let moodle = registration(
            "https://moodle.example.com",
            "https://moodle.example.com/auth",
        );
        for url in [
            "",
            "/mod/lti/return.php",
            "//moodle.example.com/",
            "https://evil.example.com/",
            "https://moodle.example.com.evil.example.com/",
            "https://evil.example.com/?https://moodle.example.com/",
            "https://evil.example.com#moodle.example.com",
            "https://evil.example.com\\@moodle.example.com/",
            "https://sub.moodle.example.com/",
            "https://moodle.example.com:8443/",
            "http://moodle.example.com/",
            "https://moodle.example.com@evil.example.com/",
            "https://user@moodle.example.com/",
            "https://user:password@moodle.example.com/",
            "https://:password@moodle.example.com/",
            "javascript:alert(1)//https://moodle.example.com/",
            "java\nscript:alert(1)",
            "data:text/html,https://moodle.example.com/",
            "blob:https://moodle.example.com/6b3c1f0e",
            "ftp://moodle.example.com/",
        ] {
            assert_eq!(ReturnUrl::check(url, &moodle), None, "{url}");
        }
    }

    #[test]
    fn a_service_is_only_on_the_platforms_own_origins() {
        let moodle = LtiPlatformRegistration {
            auth_token_url: Some("https://token.moodle.example.com:8443/token".to_string()),
            ..registration(
                "https://moodle.example.com",
                "https://login.moodle.example.com/auth",
            )
        };
        let is_allowed = |url: &str, targets| {
            let found = service_url_on_platform(url, &moodle, targets);
            assert!(found.is_none_or(|found| found.as_str() == url), "{url}");
            service_url_on_platform(url, &moodle, targets).is_some()
        };
        for targets in [AllowedTargets::PublicHttps, AllowedTargets::AlsoLocal] {
            for url in [
                "https://moodle.example.com/mod/lti/services.php/2/lineitems?type_id=1",
                "https://login.moodle.example.com/x",
                "https://token.moodle.example.com:8443/x",
            ] {
                assert!(is_allowed(url, targets), "{url}");
            }
            for url in [
                "",
                "/lineitems/1",
                "https://other.example.com/x",
                "https://moodle.example.com:8443/x",
                "https://token.moodle.example.com/x",
                "http://moodle.example.com/x",
                "https://moodle.example.com@other.example.com/x",
                "https://moodle@moodle.example.com/x",
                "https://moodle.example.com.other.example.com/x",
                "https://sub.moodle.example.com/x",
                "ftp://moodle.example.com/x",
            ] {
                assert!(!is_allowed(url, targets), "{url}");
            }
        }
        let extra = LtiPlatformRegistration {
            extra_origins: vec!["https://school.example.com".to_string()],
            ..registration(
                "https://moodle.example.com",
                "https://moodle.example.com/auth",
            )
        };
        for (url, is_allowed) in [
            ("https://school.example.com/x", true),
            ("https://school.example.com:8443/x", false),
            ("https://sub.school.example.com/x", false),
            ("http://school.example.com/x", false),
        ] {
            let found = service_url_on_platform(url, &extra, AllowedTargets::PublicHttps);
            assert_eq!(found.is_some(), is_allowed, "{url}");
            assert_eq!(ReturnUrl::check(url, &extra).is_some(), is_allowed, "{url}");
        }
        // The token endpoint is no place to send people back to.
        assert_eq!(
            ReturnUrl::check("https://token.moodle.example.com:8443/x", &moodle),
            None
        );
    }

    #[test]
    fn a_service_without_https_needs_local_targets() {
        let local = registration(
            "http://moodle.example.com",
            "http://moodle.example.com/auth",
        );
        let url = "http://moodle.example.com/x";
        assert!(service_url_on_platform(url, &local, AllowedTargets::AlsoLocal).is_some());
        assert!(service_url_on_platform(url, &local, AllowedTargets::PublicHttps).is_none());
    }

    #[test]
    fn an_issuer_that_is_not_a_url_matches_nothing() {
        let odd = registration("moodle", "data:text/plain,moodle");
        assert_eq!(ReturnUrl::check("https://moodle.example.com/", &odd), None);
        assert_eq!(ReturnUrl::check("data:text/plain,moodle", &odd), None);
    }

    async fn launch(
        conn: &mut PgConnection,
        registration_id: Uuid,
        content: LaunchContent,
    ) -> PendingLaunch {
        let launch_id = LaunchLog::new(LtiRole::Tool)
            .record_accepted(conn)
            .await
            .unwrap();
        PendingLaunch {
            launch_id,
            registration_id,
            deployment_id: Uuid::new_v4(),
            sub: "7".try_into().ok(),
            content,
            roles: vec![],
            locale: None,
            from_frame: false,
            platform_name: "Platform".to_string(),
            identity: ClaimedIdentity::default(),
        }
    }

    fn picker() -> LaunchContent {
        LaunchContent::Pick(DeepLinkingSettings {
            deep_link_return_url: "https://moodle.example.com/return".to_string(),
            accept_types: vec![],
            accept_presentation_document_targets: vec![],
            accept_multiple: None,
            accept_lineitem: None,
            data: None,
        })
    }

    #[tokio::test]
    async fn a_launch_for_the_picker_links_the_account_and_opens_nothing() {
        insert_data!(:tx, user: teacher);
        insert_data!(tx: tx; user: other);
        let mut tx = tx.as_mut().begin().await.unwrap();
        let registration = insert_lti_platform_registration(&mut tx).await.id;
        let first = launch(&mut tx, registration, picker()).await;

        let asked = open(&mut tx, &first, teacher, false).await.unwrap();
        assert!(matches!(asked, LinkStanding::Unlinked));
        for (is_confirmed, step) in [(true, "confirmed"), (false, "linked")] {
            let standing = open(&mut tx, &first, teacher, is_confirmed).await;
            assert!(
                matches!(standing.unwrap(), LinkStanding::Linked(_)),
                "{step}"
            );
        }
        let logged = lti_launches::get_by_id(&mut tx, first.launch_id)
            .await
            .unwrap();
        assert_eq!(logged.user_id, Some(teacher));
        let opened = lti_platform_link_users::get_by_user(&mut tx, teacher).await;
        assert_eq!(opened.unwrap(), Vec::new());

        let taken = open(&mut tx, &first, other, true).await.unwrap();
        assert!(matches!(taken, LinkStanding::SubLinkedElsewhere));
        let mut another_sub = launch(&mut tx, registration, picker()).await;
        another_sub.sub = "8".try_into().ok();
        let taken = open(&mut tx, &another_sub, teacher, true).await;
        assert!(matches!(taken.unwrap(), LinkStanding::UserLinkedElsewhere));

        let nobodys = PendingLaunch { sub: None, ..first };
        let refused = open(&mut tx, &nobodys, teacher, true).await.unwrap_err();
        assert_eq!(refused.rejection(), Some(LtiErrorCode::InvalidClaims));
    }

    /// The score then depends on it.
    #[tokio::test]
    async fn every_launch_records_the_role_and_notes_the_score() {
        insert_data!(:tx, :user);
        let mut tx = tx.as_mut().begin().await.unwrap();
        let registration_id = insert_lti_platform_registration(&mut tx).await.id;
        let target = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_lti_platform_resource_link(&mut tx, registration_id, target).await;
        for is_learner in [true, false, true] {
            let content = LaunchContent::Open {
                target,
                resource_link_id: link.id,
                return_url: None,
            };
            let mut launch = launch(&mut tx, registration_id, content).await;
            if !is_learner {
                launch.roles = vec![LtiClaimedRole::Instructor];
            }
            let standing = open(&mut tx, &launch, user, true).await.unwrap();
            assert!(matches!(standing, LinkStanding::Linked(_)));
            assert_eq!(
                take_lti_score_changes(&mut tx, user).await,
                [(link.id, ScoreChangeKind::Changed)]
            );
            let recorded = lti_platform_link_users::get_by_user(&mut tx, user)
                .await
                .unwrap();
            let recorded: Vec<_> = recorded.iter().map(|it| it.is_learner).collect();
            assert_eq!(recorded, [is_learner]);
        }
    }
}
