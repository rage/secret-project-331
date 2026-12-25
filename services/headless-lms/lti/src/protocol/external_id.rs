//! An id that another system chose.

use std::fmt::{Debug, Display};
use std::ops::Deref;

use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The other system's id of a person, a link or a course. Never empty, which would join unrelated ones,
/// and without NUL, which Postgres refuses to store or look up. Can identify a person, so it has no
/// `Display` and its `Debug` leaves the text out: use [`ExternalId::as_str`] where the text is wanted.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ExternalId(String);

/// The text is empty or holds a NUL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnusableId;

impl ExternalId {
    /// The id itself. Do not log it if it is a person's.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For code that takes the id of a person.
    pub fn to_secret(&self) -> SecretString {
        self.0.clone().into()
    }
}

impl TryFrom<String> for ExternalId {
    type Error = UnusableId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.is_empty() || text.contains('\0') {
            return Err(UnusableId);
        }
        Ok(Self(text))
    }
}

impl TryFrom<&str> for ExternalId {
    type Error = UnusableId;

    fn try_from(text: &str) -> Result<Self, Self::Error> {
        text.to_string().try_into()
    }
}

/// For our own ids in messages that we send.
impl From<Uuid> for ExternalId {
    fn from(id: Uuid) -> Self {
        Self(id.to_string())
    }
}

impl From<ExternalId> for String {
    fn from(id: ExternalId) -> Self {
        id.0
    }
}

impl Deref for ExternalId {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl Debug for ExternalId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExternalId(..)")
    }
}

impl Display for UnusableId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an id is empty or holds a NUL")
    }
}

impl std::error::Error for UnusableId {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_not_empty_and_has_no_nul() {
        for text in ["", "\0", "4\u{0}2"] {
            assert_eq!(ExternalId::try_from(text), Err(UnusableId));
            let json = serde_json::to_string(text).unwrap();
            assert!(serde_json::from_str::<ExternalId>(&json).is_err());
        }
        let id: ExternalId = serde_json::from_str("\" ä 42\"").unwrap();
        assert_eq!(id.as_str(), " ä 42");
        assert_eq!(serde_json::to_string(&id).unwrap(), "\" ä 42\"");
        assert!(!format!("{id:?}").contains("42"));
    }
}
