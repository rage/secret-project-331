//! The exam or course that targets of links are in, looked up anew each time: splitting or joining courses
//! moves content to another language group.

use std::collections::HashMap;

use super::target::{CourseContent, LtiTarget};
use crate::prelude::*;

/// What links open, whole or in part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScoredContent {
    /// Every language version of a course and everything in them.
    Course {
        language_group: Uuid,
    },
    Exam(Uuid),
}

impl ScoredContent {
    /// What each target is in now. Deleted content counts, because its deletion has to reach the links that
    /// open it. Leaves out what is not in any course, such as an exam's pages.
    pub async fn of_targets(
        conn: &mut PgConnection,
        targets: &[LtiTarget],
    ) -> ModelResult<HashMap<LtiTarget, Self>> {
        let ids: Vec<_> = targets
            .iter()
            .filter_map(|target| match *target {
                LtiTarget::Exam(_) | LtiTarget::Content(CourseContent::Course { .. }) => None,
                LtiTarget::Content(
                    CourseContent::Chapter(id)
                    | CourseContent::Page(id)
                    | CourseContent::Exercise {
                        exercise_language_group: id,
                    },
                ) => Some(id),
            })
            .collect();
        let mut language_groups = HashMap::new();
        if !ids.is_empty() {
            let rows = sqlx::query!(
                r#"
SELECT ch.id AS "id!",
  c.course_language_group_id AS "language_group!"
FROM chapters ch
  JOIN courses c ON c.id = ch.course_id
WHERE ch.id = ANY($1)
UNION ALL
SELECT p.id,
  c.course_language_group_id
FROM pages p
  JOIN courses c ON c.id = p.course_id
WHERE p.id = ANY($1)
UNION ALL
SELECT id,
  course_language_group_id
FROM exercise_language_groups
WHERE id = ANY($1)
                "#,
                &ids
            )
            .fetch_all(conn)
            .await?;
            language_groups.extend(rows.into_iter().map(|row| (row.id, row.language_group)));
        }
        let content_of = |target: LtiTarget| {
            let language_group = match target {
                LtiTarget::Exam(id) => return Some(Self::Exam(id)),
                LtiTarget::Content(CourseContent::Course { language_group }) => language_group,
                LtiTarget::Content(
                    CourseContent::Chapter(id)
                    | CourseContent::Page(id)
                    | CourseContent::Exercise {
                        exercise_language_group: id,
                    },
                ) => *language_groups.get(&id)?,
            };
            Some(Self::Course { language_group })
        };
        Ok(targets
            .iter()
            .filter_map(|&target| Some((target, content_of(target)?)))
            .collect())
    }

    /// As [`Self::of_targets`], of one.
    pub async fn of_target(
        conn: &mut PgConnection,
        target: LtiTarget,
    ) -> ModelResult<Option<Self>> {
        Ok(Self::of_targets(conn, &[target]).await?.remove(&target))
    }

    /// Everything in it that a link can open. The other way around from [`Self::of_targets`].
    pub(super) async fn targets(self, conn: &mut PgConnection) -> ModelResult<Vec<LtiTarget>> {
        match self {
            Self::Exam(id) => Ok(vec![LtiTarget::Exam(id)]),
            Self::Course { language_group } => {
                let contents = get_course_contents(conn, language_group).await?;
                Ok(contents.into_iter().map(LtiTarget::Content).collect())
            }
        }
    }
}

/// The course and everything in any language version of it now, deleted content included, as in
/// [`ScoredContent::of_targets`].
pub(super) async fn get_course_contents(
    conn: &mut PgConnection,
    language_group: Uuid,
) -> ModelResult<Vec<CourseContent>> {
    let parts = sqlx::query!(
        r#"
SELECT ARRAY(
    SELECT ch.id
    FROM chapters ch
      JOIN courses c ON c.id = ch.course_id
    WHERE c.course_language_group_id = $1
  ) AS "chapters!",
  ARRAY(
    SELECT p.id
    FROM pages p
      JOIN courses c ON c.id = p.course_id
    WHERE c.course_language_group_id = $1
  ) AS "pages!",
  ARRAY(
    SELECT id
    FROM exercise_language_groups
    WHERE course_language_group_id = $1
  ) AS "exercises!"
        "#,
        language_group
    )
    .fetch_one(conn)
    .await?;
    let exercises = parts.exercises.into_iter();
    Ok(std::iter::once(CourseContent::Course { language_group })
        .chain(parts.chapters.into_iter().map(CourseContent::Chapter))
        .chain(parts.pages.into_iter().map(CourseContent::Page))
        .chain(exercises.map(|id| CourseContent::Exercise {
            exercise_language_group: id,
        }))
        .collect())
}
