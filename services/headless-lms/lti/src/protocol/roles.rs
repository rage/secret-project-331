//! The role vocabulary: full URIs on output, bare names also accepted on input.

use std::fmt::Display;

use serde::{Deserialize, Serialize};

const CONTEXT_ROLE: &str = "http://purl.imsglobal.org/vocab/lis/v2/membership#";
const TEST_USER_ROLE: &str = "http://purl.imsglobal.org/vocab/lti/system/person#TestUser";
const INSTRUCTOR_SUB_ROLE: &str = "http://purl.imsglobal.org/vocab/lis/v2/membership/Instructor#";

/// A role the other system claims for the user. Never grants anything in this app.
///
/// Only roles in the launched context are named. Institution and system roles stay in `Other`,
/// because an instructor of the institution can be a learner in this context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum LtiClaimedRole {
    Administrator,
    ContentDeveloper,
    Instructor,
    /// A sub-role: senders should add `Instructor` next to it.
    TeachingAssistant,
    Learner,
    Mentor,
    /// Any role outside the vocabulary, as received.
    Other(String),
}

/// Whether a launch with these roles is a learner's: with `Learner`, or without any staff role, because a
/// platform can use roles of its own.
pub(crate) fn is_learner(roles: &[LtiClaimedRole]) -> bool {
    let is_staff = |role: &LtiClaimedRole| match role {
        LtiClaimedRole::Administrator
        | LtiClaimedRole::ContentDeveloper
        | LtiClaimedRole::Instructor
        | LtiClaimedRole::TeachingAssistant
        | LtiClaimedRole::Mentor => true,
        LtiClaimedRole::Learner | LtiClaimedRole::Other(_) => false,
    };
    roles.contains(&LtiClaimedRole::Learner) || !roles.iter().any(is_staff)
}

impl LtiClaimedRole {
    /// Marks a user the platform made up, such as for a teacher's student preview.
    pub fn is_test_user(&self) -> bool {
        matches!(self, Self::Other(role) if role == TEST_USER_ROLE)
    }

    /// Whether the roles are those of a user that the platform made up, for example for a preview.
    pub(crate) fn has_test_user(roles: &[Self]) -> bool {
        roles.iter().any(Self::is_test_user)
    }
}

impl Display for LtiClaimedRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (prefix, name) = match self {
            Self::Administrator => (CONTEXT_ROLE, "Administrator"),
            Self::ContentDeveloper => (CONTEXT_ROLE, "ContentDeveloper"),
            Self::Instructor => (CONTEXT_ROLE, "Instructor"),
            Self::TeachingAssistant => (INSTRUCTOR_SUB_ROLE, "TeachingAssistant"),
            Self::Learner => (CONTEXT_ROLE, "Learner"),
            Self::Mentor => (CONTEXT_ROLE, "Mentor"),
            Self::Other(role) => ("", role.as_str()),
        };
        write!(f, "{prefix}{name}")
    }
}

impl From<LtiClaimedRole> for String {
    fn from(role: LtiClaimedRole) -> Self {
        role.to_string()
    }
}

impl From<String> for LtiClaimedRole {
    fn from(role: String) -> Self {
        let name = role.strip_prefix(CONTEXT_ROLE).unwrap_or(&role);
        match name {
            "Administrator" => Self::Administrator,
            "ContentDeveloper" => Self::ContentDeveloper,
            "Instructor" => Self::Instructor,
            "Learner" => Self::Learner,
            "Mentor" => Self::Mentor,
            _ if role.strip_prefix(INSTRUCTOR_SUB_ROLE).unwrap_or(&role) == "TeachingAssistant" => {
                Self::TeachingAssistant
            }
            _ => Self::Other(role),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_uris_round_trip() {
        for (role, uri) in [
            (
                LtiClaimedRole::Administrator,
                "http://purl.imsglobal.org/vocab/lis/v2/membership#Administrator",
            ),
            (
                LtiClaimedRole::ContentDeveloper,
                "http://purl.imsglobal.org/vocab/lis/v2/membership#ContentDeveloper",
            ),
            (
                LtiClaimedRole::Instructor,
                "http://purl.imsglobal.org/vocab/lis/v2/membership#Instructor",
            ),
            (
                LtiClaimedRole::TeachingAssistant,
                "http://purl.imsglobal.org/vocab/lis/v2/membership/Instructor#TeachingAssistant",
            ),
            (
                LtiClaimedRole::Learner,
                "http://purl.imsglobal.org/vocab/lis/v2/membership#Learner",
            ),
            (
                LtiClaimedRole::Mentor,
                "http://purl.imsglobal.org/vocab/lis/v2/membership#Mentor",
            ),
        ] {
            assert_eq!(serde_json::to_value(&role).unwrap(), uri);
            assert_eq!(LtiClaimedRole::from(uri.to_string()), role);
        }
    }

    #[test]
    fn staff_who_are_not_learners_too_are_told_apart() {
        let officer = || LtiClaimedRole::Other("Officer".to_string());
        for (roles, expected) in [
            (vec![], true),
            (vec![officer()], true),
            (vec![LtiClaimedRole::Learner, LtiClaimedRole::Mentor], true),
            (vec![officer(), LtiClaimedRole::Instructor], false),
            (vec![LtiClaimedRole::TeachingAssistant], false),
        ] {
            assert_eq!(is_learner(&roles), expected, "{roles:?}");
        }
    }

    #[test]
    fn bare_names_are_accepted() {
        for (name, role) in [
            ("Instructor", LtiClaimedRole::Instructor),
            ("Learner", LtiClaimedRole::Learner),
            ("TeachingAssistant", LtiClaimedRole::TeachingAssistant),
        ] {
            assert_eq!(LtiClaimedRole::from(name.to_string()), role);
        }
    }

    #[test]
    fn institution_and_unknown_roles_are_kept_as_received() {
        for text in [
            "http://purl.imsglobal.org/vocab/lis/v2/institution/person#Instructor",
            "http://purl.imsglobal.org/vocab/lis/v2/system/person#Administrator",
            "http://purl.imsglobal.org/vocab/lis/v2/membership#Officer",
            "instructor",
            "",
        ] {
            let role = LtiClaimedRole::from(text.to_string());
            assert_eq!(role, LtiClaimedRole::Other(text.to_string()));
            assert_eq!(serde_json::to_value(&role).unwrap(), text);
        }
    }
}
