//! What a platform's link opens.

use std::fmt::Display;
use std::str::FromStr;

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, Postgres, Type};

use crate::prelude::*;

/// What a launch opens, written `<kind>:<uuid>` in the `target` custom parameter and in the database.
///
/// Always read from custom parameters and never keyed on `resource_link.id`, so links copied inside
/// the LMS keep working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum LtiTarget {
    Exam(Uuid),
    Content(CourseContent),
}

/// A course or something in it. Courses and exercises name a language group, not one language version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CourseContent {
    Course { language_group: Uuid },
    Chapter(Uuid),
    Page(Uuid),
    Exercise { exercise_language_group: Uuid },
}

/// The text is not `<kind>:<uuid>` of a known kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLtiTarget;

impl LtiTarget {
    /// The custom parameter that carries the target.
    pub const CUSTOM_PARAMETER: &'static str = "target";
    /// How the text of an exam starts, for SQL that treats exams differently.
    pub const EXAM_PREFIX: &'static str = "exam:";
}

impl From<CourseContent> for LtiTarget {
    fn from(content: CourseContent) -> Self {
        Self::Content(content)
    }
}

impl Display for LtiTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exam(id) => write!(f, "{}{id}", Self::EXAM_PREFIX),
            Self::Content(content) => content.fmt(f),
        }
    }
}

impl Display for CourseContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Course { language_group } => write!(f, "course:{language_group}"),
            Self::Chapter(id) => write!(f, "chapter:{id}"),
            Self::Page(id) => write!(f, "page:{id}"),
            Self::Exercise {
                exercise_language_group,
            } => write!(f, "exercise:{exercise_language_group}"),
        }
    }
}

impl Display for InvalidLtiTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not an LTI target")
    }
}

impl std::error::Error for InvalidLtiTarget {}

impl FromStr for LtiTarget {
    type Err = InvalidLtiTarget;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (kind, id) = s.split_once(':').ok_or(InvalidLtiTarget)?;
        let id = Uuid::parse_str(id).map_err(|_| InvalidLtiTarget)?;
        let content = match kind {
            "exam" => return Ok(Self::Exam(id)),
            "course" => CourseContent::Course { language_group: id },
            "chapter" => CourseContent::Chapter(id),
            "page" => CourseContent::Page(id),
            "exercise" => CourseContent::Exercise {
                exercise_language_group: id,
            },
            _ => return Err(InvalidLtiTarget),
        };
        Ok(Self::Content(content))
    }
}

impl From<LtiTarget> for String {
    fn from(target: LtiTarget) -> Self {
        target.to_string()
    }
}

impl TryFrom<String> for LtiTarget {
    type Error = InvalidLtiTarget;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl Type<Postgres> for LtiTarget {
    fn type_info() -> PgTypeInfo {
        <String as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <String as Type<Postgres>>::compatible(ty)
    }
}

impl PgHasArrayType for LtiTarget {
    fn array_type_info() -> PgTypeInfo {
        <String as PgHasArrayType>::array_type_info()
    }
}

/// A row that does not parse fails the whole query, so the columns have a check.
impl<'r> Decode<'r, Postgres> for LtiTarget {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Ok(<&str as Decode<Postgres>>::decode(value)?.parse()?)
    }
}

impl<'q> Encode<'q, Postgres> for LtiTarget {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <String as Encode<Postgres>>::encode_by_ref(&self.to_string(), buf)
    }
}

/// A table with targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetTable {
    PlatformResourceLinks,
    PlatformLinkUsers,
}

/// Writes `text` as the target of one row of the table.
///
/// Only for testing which texts the database refuses: whatever is not an [`LtiTarget`] could not be
/// read back.
pub async fn store_text_for_testing(
    conn: &mut PgConnection,
    table: TargetTable,
    id: Uuid,
    text: &str,
) -> ModelResult<()> {
    match table {
        TargetTable::PlatformResourceLinks => {
            sqlx::query!(
                "UPDATE lti_platform_resource_links SET target = $2 WHERE id = $1",
                id,
                text
            )
            .execute(conn)
            .await?
        }
        TargetTable::PlatformLinkUsers => {
            sqlx::query!(
                "UPDATE lti_platform_link_users SET target = $2 WHERE id = $1",
                id,
                text
            )
            .execute(conn)
            .await?
        }
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::{lti_platform_link_users, lti_platform_resource_links};
    use crate::test_helper::*;

    fn one_of_each(id: Uuid) -> [LtiTarget; 5] {
        [
            LtiTarget::Exam(id),
            CourseContent::Course { language_group: id }.into(),
            CourseContent::Chapter(id).into(),
            CourseContent::Page(id).into(),
            CourseContent::Exercise {
                exercise_language_group: id,
            }
            .into(),
        ]
    }

    #[test]
    fn targets_round_trip() {
        let id = Uuid::new_v4();
        for (target, kind) in one_of_each(id)
            .into_iter()
            .zip(["exam", "course", "chapter", "page", "exercise"])
        {
            assert_eq!(target.to_string(), format!("{kind}:{id}"));
            assert_eq!(target.to_string().parse(), Ok(target));
            let json = serde_json::to_string(&target).unwrap();
            assert_eq!(json, format!("\"{target}\""));
            assert_eq!(serde_json::from_str::<LtiTarget>(&json).unwrap(), target);
        }
    }

    #[test]
    fn other_text_is_an_invalid_target() {
        for text in [
            "",
            "exam",
            "exam:",
            "exam:1",
            "quiz:c5ed17ea-0000-4a5e-9e6e-c0de00000000",
        ] {
            assert_eq!(text.parse::<LtiTarget>(), Err(InvalidLtiTarget));
        }
    }

    /// The check lets every target through and nothing that would fail to parse.
    #[tokio::test]
    async fn the_database_takes_targets_and_no_other_text() {
        insert_data!(:tx, :user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let mut link = Uuid::nil();
        for target in one_of_each(Uuid::new_v4()) {
            link =
                insert_opened_lti_platform_link(tx.as_mut(), registration, target, &[user]).await;
            let stored = lti_platform_resource_links::get_by_id(tx.as_mut(), link)
                .await
                .unwrap();
            assert_eq!(stored.target, target);
        }
        let id = Uuid::new_v4();
        let opening = lti_platform_link_users::get_by_user(tx.as_mut(), user)
            .await
            .unwrap()[0]
            .id;
        for (table, row) in [
            (TargetTable::PlatformResourceLinks, link),
            (TargetTable::PlatformLinkUsers, opening),
        ] {
            for text in [
                String::new(),
                "exam:1".to_string(),
                format!("quiz:{id}"),
                format!("exam:{id}\n"),
                format!(" exam:{id}"),
            ] {
                let mut attempt = tx.as_mut().begin().await.unwrap();
                let error = store_text_for_testing(&mut attempt, table, row, &text)
                    .await
                    .unwrap_err();
                assert!(
                    error.message().contains("violates check constraint"),
                    "{table:?} {text}: {error}"
                );
                attempt.rollback().await.unwrap();
            }
        }
    }
}
