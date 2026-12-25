//! The `id_token` claims sent to a tool.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::courses::Course;
use headless_lms_models::lti::lti_tool_notices::LtiToolNoticeContent;
use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use headless_lms_models::roles::{self, UserRole};
use headless_lms_models::user_details::{self, UserDetail};
use sqlx::PgConnection;
use url::Url;
use uuid::Uuid;

use super::token::available_scopes;
use super::urls;
use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::protocol::ags::AgsEndpointClaim;
use crate::protocol::claims::{
    Audience, ClaimedIdentity, ContextClaim, JwtClaims, LTI_VERSION, LaunchClaims,
    LaunchPresentationClaim, ResourceLinkClaim, ToolPlatformClaim,
};
use crate::protocol::deep_linking::DeepLinkingSettings;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::protocol::roles::LtiClaimedRole;

/// The tool posts the token to itself at once; the rest is allowance for clock differences.
const TOKEN_LIFETIME: TimeDelta = TimeDelta::minutes(5);

/// What is launched: the same for every user who opens it.
#[derive(Debug, Clone)]
pub struct LaunchDetails {
    pub tool: LtiToolRegistration,
    pub message_type: LtiMessageType,
    pub target_link_uri: String,
    /// The `lti_tool_resource_links` row; `None` for a test launch.
    pub tool_resource_link_id: Option<Uuid>,
    /// `None` for deep linking, which picks what to link to.
    pub resource_link: Option<ResourceLinkClaim>,
    /// The LTI context, if the launch happens in one.
    pub course: Option<Course>,
    /// The courses that `course` was copied from, the nearest first.
    pub course_history: Vec<Uuid>,
    /// The links that this one was copied from together with their courses, the nearest first.
    pub resource_link_history: Vec<Uuid>,
    /// The link's own parameters. The tool's win over them.
    pub custom_parameters: BTreeMap<String, String>,
    pub has_line_item: bool,
    pub presentation: LaunchPresentationClaim,
    /// Only for deep linking.
    pub deep_linking_settings: Option<DeepLinkingSettings>,
}

/// Who opens it, as the tool may know them.
#[derive(Debug, Clone)]
pub struct LaunchUser {
    /// From `lti_tool_user_ids`, never the user id.
    pub sub: ExternalId,
    pub roles: Vec<LtiClaimedRole>,
    pub identity: ClaimedIdentity,
}

/// The claims of a launch's `id_token`, ready to sign. `nonce` is the tool's own, from its request.
pub fn launch_claims(
    app_conf: &ApplicationConfiguration,
    launch: &LaunchDetails,
    user: LaunchUser,
    nonce: String,
    now: DateTime<Utc>,
) -> LtiResult<LaunchClaims> {
    Ok(LaunchClaims {
        jwt: JwtClaims {
            iss: urls::issuer(app_conf),
            aud: Audience::One(launch.tool.client_id.clone()),
            azp: None,
            exp: (now + TOKEN_LIFETIME).timestamp(),
            iat: JwtClaims::issued_at(now),
            nonce: Some(nonce),
        },
        custom: custom_claim(launch, &user)?,
        sub: Some(user.sub),
        identity: user.identity,
        message_type: launch.message_type,
        version: LTI_VERSION.to_string(),
        deployment_id: urls::deployment_id(&launch.tool),
        target_link_uri: Some(launch.target_link_uri.clone()),
        roles: Some(user.roles),
        resource_link: launch.resource_link.clone(),
        context: launch.course.as_ref().map(context_claim),
        launch_presentation: Some(launch.presentation.clone()),
        tool_platform: Some(tool_platform_claim(app_conf)),
        deep_linking_settings: launch.deep_linking_settings.clone(),
        ags: ags_claim(app_conf, launch),
    })
}

/// The course is the context, not the course instance: points are per course.
fn context_claim(course: &Course) -> ContextClaim {
    ContextClaim {
        id: course.id.into(),
        label: Some(course.slug.clone()),
        title: Some(course.name.clone()),
        types: Some(vec![ContextClaim::COURSE_OFFERING.to_string()]),
    }
}

fn tool_platform_claim(app_conf: &ApplicationConfiguration) -> ToolPlatformClaim {
    let conf = &app_conf.lti_configuration;
    let host = || Some(Url::parse(&app_conf.base_url).ok()?.host_str()?.to_string());
    let guid = conf.platform_guid.clone().or_else(host);
    ToolPlatformClaim {
        guid: Some(guid.unwrap_or_else(|| urls::issuer(app_conf))),
        name: Some(conf.platform_name.clone()),
        product_family_code: Some(conf.platform_product_family_code.clone()),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    }
}

fn ags_claim(
    app_conf: &ApplicationConfiguration,
    launch: &LaunchDetails,
) -> Option<AgsEndpointClaim> {
    let course = launch.course.as_ref()?;
    let scope = available_scopes(&launch.tool.allowed_scopes);
    // Without a scope a launch says nothing about line items.
    (!scope.is_empty()).then(|| AgsEndpointClaim {
        scope: scope.into_iter().map(str::to_string).collect(),
        lineitems: Some(urls::ags_lineitems(app_conf, course.id)),
        lineitem: launch
            .tool_resource_link_id
            .filter(|_| launch.has_line_item)
            .map(|id| urls::ags_lineitem(app_conf, id)),
    })
}

fn custom_claim(launch: &LaunchDetails, user: &LaunchUser) -> LtiResult<BTreeMap<String, String>> {
    let tool_parameters: BTreeMap<String, String> =
        serde_json::from_value(launch.tool.custom_parameters.clone()).map_err(|error| {
            LtiError::new(
                LtiErrorType::Configuration,
                "The tool's custom parameters are not an object of strings",
                Some(error.into()),
            )
        })?;
    // An administrator's setting, such as a customer id, must not change from course to course.
    let mut parameters = launch.custom_parameters.clone();
    parameters.extend(tool_parameters);
    for value in parameters.values_mut() {
        if let Some(substitute) = substitute(value, launch, user) {
            *value = substitute;
        }
    }
    Ok(parameters)
}

type Substitution = fn(&LaunchDetails, &LaunchUser) -> Option<String>;

fn joined<T: ToString>(values: &[T]) -> String {
    let values: Vec<String> = values.iter().map(T::to_string).collect();
    values.join(",")
}

fn context_title(launch: &LaunchDetails, _: &LaunchUser) -> Option<String> {
    context_claim(launch.course.as_ref()?).title
}

fn context_label(launch: &LaunchDetails, _: &LaunchUser) -> Option<String> {
    context_claim(launch.course.as_ref()?).label
}

/// The substitution variables with what each stands for, `None` if the launch has no value for it. None
/// adds personal data to what the launch sends anyway.
const SUBSTITUTIONS: [(&str, Substitution); 12] = [
    ("User.id", |_, user| Some(user.sub.as_str().to_string())),
    ("Membership.role", |_, user| Some(joined(&user.roles))),
    ("Context.id", |launch, _| {
        launch.course.as_ref().map(|course| course.id.to_string())
    }),
    ("Context.id.history", |launch, _| {
        Some(joined(&launch.course_history))
    }),
    ("Context.title", context_title),
    ("Context.label", context_label),
    ("CourseSection.title", context_title),
    ("CourseSection.label", context_label),
    ("ResourceLink.id", |launch, _| {
        launch
            .resource_link
            .as_ref()
            .map(|link| link.id.as_str().to_string())
    }),
    ("ResourceLink.id.history", |launch, _| {
        Some(joined(&launch.resource_link_history))
    }),
    ("ResourceLink.title", |launch, _| {
        launch.resource_link.as_ref()?.title.clone()
    }),
    ("ResourceLink.description", |launch, _| {
        launch.resource_link.as_ref()?.description.clone()
    }),
];

/// What a value that is a substitution variable stands for, empty if this launch has no value for it.
/// `None` leaves the value as it is, which tells the tool that the variable is not supported.
fn substitute(value: &str, launch: &LaunchDetails, user: &LaunchUser) -> Option<String> {
    let variable = value.strip_prefix('$')?;
    let (_, substitution) = SUBSTITUTIONS.iter().find(|(name, _)| *name == variable)?;
    Some(substitution(launch, user).unwrap_or_default())
}

/// The user's roles in the course, or outside any course their global ones.
pub async fn roles_for(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Option<Uuid>,
) -> LtiResult<Vec<LtiClaimedRole>> {
    let roles: Vec<UserRole> = match course_id {
        Some(course_id) => roles::get_course_related_roles(conn, course_id)
            .await?
            .into_iter()
            .filter(|role| role.user_id == user_id)
            .map(|role| role.role)
            .collect(),
        None => roles::get_roles(conn, user_id)
            .await?
            .into_iter()
            .filter(|role| role.is_global())
            .map(|role| role.role)
            .collect(),
    };
    Ok(claimed_roles(&roles))
}

/// Admins can do what teachers can, so tools see both as instructors.
fn claimed_roles(roles: &[UserRole]) -> Vec<LtiClaimedRole> {
    if roles.contains(&UserRole::Teacher) || roles.contains(&UserRole::Admin) {
        vec![LtiClaimedRole::Instructor]
    } else if roles.contains(&UserRole::Assistant) {
        vec![
            LtiClaimedRole::Instructor,
            LtiClaimedRole::TeachingAssistant,
        ]
    } else {
        vec![LtiClaimedRole::Learner]
    }
}

/// The name and email the tool gets: what its settings allow and the user has been `shown`. Not even
/// read when nothing may be shared.
pub(crate) async fn identity_for(
    conn: &mut PgConnection,
    tool: &LtiToolRegistration,
    user_id: Uuid,
    shown: LtiToolNoticeContent,
) -> LtiResult<ClaimedIdentity> {
    if !(tool.share_name && shown.shows_name) && !(tool.share_email && shown.shows_email) {
        return Ok(ClaimedIdentity::default());
    }
    let details = user_details::get_user_details_by_user_id(conn, user_id).await?;
    Ok(shared_identity(tool, &details, shown))
}

fn shared_identity(
    tool: &LtiToolRegistration,
    details: &UserDetail,
    shown: LtiToolNoticeContent,
) -> ClaimedIdentity {
    let mut identity = ClaimedIdentity::default();
    if tool.share_name && shown.shows_name {
        identity.name =
            user_details::full_name(details.first_name.as_deref(), details.last_name.as_deref())
                .map(Into::into);
        identity.given_name = details.first_name.clone().map(Into::into);
        identity.family_name = details.last_name.clone().map(Into::into);
    }
    if tool.share_email && shown.shows_email {
        identity.email = Some(details.email.clone().into());
    }
    identity
}

#[cfg(test)]
pub(super) fn test_tool() -> LtiToolRegistration {
    let now = Utc::now();
    LtiToolRegistration {
        id: Uuid::new_v4(),
        created_at: now,
        updated_at: now,
        deleted_at: None,
        name: "Tool".to_string(),
        state: headless_lms_models::lti::LtiRegistrationState::Active,
        client_id: "client".to_string(),
        login_url: "https://tool.example.com/login".to_string(),
        target_link_uri: "https://tool.example.com/launch".to_string(),
        deep_linking_url: None,
        redirect_uris: vec![],
        jwks_url: None,
        public_key_pem: None,
        allowed_scopes: vec![],
        share_name: false,
        share_email: false,
        allow_media_capture: false,
        custom_parameters: serde_json::json!({}),
        operator_name: None,
        privacy_policy_url: None,
    }
}

#[cfg(test)]
mod tests {
    use headless_lms_utils::secret_string::expose_option;
    use serde_json::{Value, json};

    use super::test_tool as tool;
    use super::*;
    use crate::protocol::ags::SCOPE_SCORE;

    fn launch(tool: LtiToolRegistration) -> LaunchDetails {
        LaunchDetails {
            tool,
            message_type: LtiMessageType::ResourceLinkRequest,
            target_link_uri: "https://tool.example.com/item".to_string(),
            tool_resource_link_id: None,
            resource_link: Some(ResourceLinkClaim {
                id: "link-1".try_into().unwrap(),
                title: Some("Title".to_string()),
                description: None,
            }),
            course: None,
            course_history: Vec::new(),
            resource_link_history: Vec::new(),
            custom_parameters: BTreeMap::new(),
            has_line_item: false,
            presentation: LaunchPresentationClaim::default(),
            deep_linking_settings: None,
        }
    }

    fn user() -> LaunchUser {
        LaunchUser {
            sub: "the-sub".try_into().unwrap(),
            roles: vec![LtiClaimedRole::Learner],
            identity: ClaimedIdentity::default(),
        }
    }

    fn token(launch: &LaunchDetails) -> Value {
        let app_conf = ApplicationConfiguration::mock_conf().unwrap();
        let claims =
            launch_claims(&app_conf, launch, user(), "nonce".to_string(), Utc::now()).unwrap();
        serde_json::to_value(claims).unwrap()
    }

    fn claim(name: &str) -> String {
        format!("https://purl.imsglobal.org/spec/lti/claim/{name}")
    }

    const AGS_CLAIM: &str = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint";

    fn details() -> UserDetail {
        let now = Utc::now();
        UserDetail {
            user_id: Uuid::new_v4(),
            created_at: now,
            updated_at: now,
            email: "first@example.com".to_string(),
            first_name: Some("First".to_string()),
            last_name: Some("Last".to_string()),
            country: None,
            email_communication_consent: None,
            email_verified_at: None,
            email_verified_method: None,
        }
    }

    #[test]
    fn personal_data_needs_both_the_tools_setting_and_the_notice() {
        // Bit 1 is the name, bit 2 the email address.
        for (shared, shown) in (0..4).flat_map(|shared| (0..4).map(move |shown| (shared, shown))) {
            let (share_name, share_email) = (shared & 1 != 0, shared & 2 != 0);
            let shown = LtiToolNoticeContent {
                shows_name: shown & 1 != 0,
                shows_email: shown & 2 != 0,
                ..Default::default()
            };
            let names = share_name && shown.shows_name;
            let email = share_email && shown.shows_email;
            let tool = LtiToolRegistration {
                share_name,
                share_email,
                ..tool()
            };
            let identity = shared_identity(&tool, &details(), shown);
            assert_eq!(expose_option(&identity.name), names.then_some("First Last"));
            assert_eq!(
                expose_option(&identity.given_name),
                names.then_some("First")
            );
            assert_eq!(
                expose_option(&identity.family_name),
                names.then_some("Last")
            );
            assert_eq!(
                expose_option(&identity.email),
                email.then_some("first@example.com")
            );
        }
    }

    #[test]
    fn outside_a_course_there_is_no_context_and_no_service() {
        let mut tool = tool();
        tool.allowed_scopes = vec![SCOPE_SCORE.to_string()];
        let token = token(&launch(tool));
        for absent in [&claim("context"), AGS_CLAIM] {
            assert!(token.get(absent).is_none(), "{absent}");
        }
        assert_eq!(token["iss"], "http://project-331.local");
        assert_eq!(token["aud"], "client");
        assert_eq!(token["sub"], "the-sub");
        assert_eq!(token["nonce"], "nonce");
        assert_eq!(
            token["exp"].as_i64().unwrap() - token["iat"].as_i64().unwrap(),
            305
        );
        assert_eq!(
            token[claim("tool_platform")]["guid"],
            json!("project-331.local")
        );
    }

    #[test]
    fn the_platform_identity_comes_from_the_configuration() {
        let mut app_conf = ApplicationConfiguration::mock_conf().unwrap();
        let identity = |app_conf: &ApplicationConfiguration| {
            let claim = tool_platform_claim(app_conf);
            [claim.guid, claim.name, claim.product_family_code].map(Option::unwrap)
        };
        assert_eq!(
            identity(&app_conf),
            ["project-331.local", "MOOC.fi", "moocfi"]
        );
        let conf = &mut app_conf.lti_configuration;
        conf.platform_guid = Some("guid".to_string());
        conf.platform_name = "Name".to_string();
        conf.platform_product_family_code = "code".to_string();
        assert_eq!(identity(&app_conf), ["guid", "Name", "code"]);
    }

    #[test]
    fn tool_parameters_win_and_only_whole_known_variables_are_replaced() {
        let mut tool = tool();
        tool.custom_parameters = json!({
            "from_tool": "1",
            "both": "tool",
            "user": "$User.id",
            "title": "$ResourceLink.title",
            "description": "$ResourceLink.description",
            "link": "$ResourceLink.id",
            "context": "$Context.id",
            "role": "$Membership.role",
            "history": "$ResourceLink.id.history",
            "unknown": "$Person.name.full",
            "part": "id-$User.id",
        });
        let mut launch = launch(tool);
        launch.custom_parameters = BTreeMap::from(
            [("both", "link"), ("from_link", "2")]
                .map(|(name, value)| (name.to_string(), value.to_string())),
        );
        assert_eq!(
            token(&launch)[claim("custom")],
            json!({
                "from_tool": "1",
                "both": "tool",
                "from_link": "2",
                "user": "the-sub",
                "title": "Title",
                "description": "",
                "link": "link-1",
                "context": "",
                "role": "http://purl.imsglobal.org/vocab/lis/v2/membership#Learner",
                "history": "",
                "unknown": "$Person.name.full",
                "part": "id-$User.id",
            })
        );
    }

    /// The custom claim of a launch whose tool asks for these variables, each under its own name.
    fn custom_of(mut launch: LaunchDetails, variables: &[&str]) -> Value {
        launch.tool.custom_parameters = variables
            .iter()
            .map(|name| (name.to_string(), json!(format!("${name}"))))
            .collect();
        token(&launch)[claim("custom")].clone()
    }

    #[test]
    fn course_variables_are_empty_in_a_test_launch() {
        let test_launch = launch(tool());
        assert!(test_launch.course.is_none());
        assert_eq!(
            custom_of(
                test_launch,
                &[
                    "Context.id",
                    "Context.id.history",
                    "Context.title",
                    "Context.unknown"
                ]
            ),
            json!({
                "Context.id": "",
                "Context.id.history": "",
                "Context.title": "",
                "Context.unknown": "$Context.unknown",
            })
        );
    }

    #[test]
    fn link_variables_are_empty_in_content_selection() {
        let mut selection = launch(tool());
        selection.message_type = LtiMessageType::DeepLinkingRequest;
        selection.resource_link = None;
        assert_eq!(
            custom_of(
                selection,
                &[
                    "ResourceLink.id",
                    "ResourceLink.title",
                    "ResourceLink.description",
                    "ResourceLink.unknown",
                ]
            ),
            json!({
                "ResourceLink.id": "",
                "ResourceLink.title": "",
                "ResourceLink.description": "",
                "ResourceLink.unknown": "$ResourceLink.unknown",
            })
        );
    }
}
