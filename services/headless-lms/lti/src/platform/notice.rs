//! Whether a learner must see the notice before a launch, and what it says.

mod texts;

use headless_lms_authorization::authorize_access_to_course_material;
use headless_lms_models::courses;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_tool_notices::LtiToolNoticeContent;
use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use headless_lms_utils::strings::non_empty_trimmed;
use sqlx::PgConnection;
use url::Url;
use uuid::Uuid;

use super::links;
use crate::error::{LtiResult, is_allowed};

pub use texts::NoticeTexts;

/// What a tool receives, as the page before its first launch says it.
#[derive(Debug, Clone)]
pub struct Notice {
    pub tool_name: String,
    pub operator_name: Option<String>,
    pub privacy_policy_url: Option<Url>,
    pub content: LtiToolNoticeContent,
    /// Of the course; other languages than ours get English.
    pub language: String,
}

impl Notice {
    pub(super) fn new(
        tool: &LtiToolRegistration,
        content: LtiToolNoticeContent,
        language: Option<&str>,
    ) -> Self {
        Self {
            tool_name: tool.name.clone(),
            operator_name: operator_name(tool),
            privacy_policy_url: privacy_policy_url(tool),
            content,
            language: language.unwrap_or_default().to_string(),
        }
    }
}

/// `None` if nobody has filled it in.
fn operator_name(tool: &LtiToolRegistration) -> Option<String> {
    non_empty_trimmed(tool.operator_name.as_deref()?).map(str::to_string)
}

/// `None` also for an address that a link must not have, such as `javascript:`.
fn privacy_policy_url(tool: &LtiToolRegistration) -> Option<Url> {
    Url::parse(tool.privacy_policy_url.as_deref()?)
        .ok()
        .filter(|url| matches!(url.scheme(), "https" | "http"))
}

/// What the tool's settings let it have, beyond what every tool gets. `opens_link` is `false` for a
/// content picker, which is opened from no link.
pub(super) fn received_by(tool: &LtiToolRegistration, opens_link: bool) -> LtiToolNoticeContent {
    LtiToolNoticeContent {
        shows_name: tool.share_name,
        shows_email: tool.share_email,
        shows_link: opens_link,
    }
}

/// Whether a notice that said `shown` still says everything that the tool receives. The only place
/// that decides when the notice is shown again.
pub(super) fn is_covered(received: LtiToolNoticeContent, shown: LtiToolNoticeContent) -> bool {
    // Without `..`, so that a new field must be handled here.
    let LtiToolNoticeContent {
        shows_name,
        shows_email,
        shows_link,
    } = received;
    (shown.shows_name || !shows_name)
        && (shown.shows_email || !shows_email)
        && (shown.shows_link || !shows_link)
}

/// What the tool receives, for reading at any time. `None` if the user cannot see the course, or the
/// tool is not available there. Reading it does not stand in for the notice before a launch.
pub async fn for_reading(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    tool_registration_id: Uuid,
) -> LtiResult<Option<Notice>> {
    let Some(course) = courses::get_course(conn, course_id).await.optional()? else {
        return Ok(None);
    };
    let access = authorize_access_to_course_material(conn, user_id, course_id).await;
    if !is_allowed(access)? {
        return Ok(None);
    }
    let Some(tool) = links::available_tool(conn, course_id, tool_registration_id).await? else {
        return Ok(None);
    };
    let content = received_by(&tool, true);
    Ok(Some(Notice::new(
        &tool,
        content,
        Some(&course.language_code),
    )))
}

#[cfg(test)]
mod tests {
    use super::super::claims::test_tool;
    use super::*;

    fn content(bits: u8) -> LtiToolNoticeContent {
        LtiToolNoticeContent {
            shows_name: bits & 1 != 0,
            shows_email: bits & 2 != 0,
            shows_link: bits & 4 != 0,
        }
    }

    #[test]
    fn only_growth_needs_a_new_notice() {
        for received in 0..8 {
            for shown in 0..8 {
                assert_eq!(
                    is_covered(content(received), content(shown)),
                    received & !shown == 0,
                    "{received:03b} {shown:03b}"
                );
            }
        }
    }

    #[test]
    fn the_content_follows_the_settings() {
        let mut tool = test_tool();
        assert_eq!(received_by(&tool, false), content(0));
        assert_eq!(received_by(&tool, true), content(4));
        tool.share_name = true;
        assert_eq!(received_by(&tool, false), content(1));
        tool.share_email = true;
        assert_eq!(received_by(&tool, false), content(3));
    }

    #[test]
    fn blank_operators_and_unsafe_policies_count_as_missing() {
        let mut tool = test_tool();
        for operator in [None, Some(""), Some("  ")] {
            tool.operator_name = operator.map(str::to_string);
            assert_eq!(operator_name(&tool), None);
        }
        for policy in [
            None,
            Some(""),
            Some("javascript:alert(1)"),
            Some("/privacy"),
        ] {
            tool.privacy_policy_url = policy.map(str::to_string);
            assert_eq!(privacy_policy_url(&tool), None);
        }
        tool.privacy_policy_url = Some("https://tool.example.com/privacy".to_string());
        assert!(privacy_policy_url(&tool).is_some());
    }
}
