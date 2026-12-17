//! Exercise numbers, derived from a course's material order and its [`ExerciseNumbering`]. The one
//! place numbers are computed: the course material, staff views, exports, the AI tools and the
//! native client API all read them from here, so they always agree.

use crate::courses::ExerciseNumbering;
use crate::prelude::*;
use utoipa::ToSchema;

/// One exercise's number in its course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ExerciseNumber {
    pub exercise_id: Uuid,
    pub chapter_number: i32,
    /// From 1: the position in the chapter for `per_chapter`, in the course for `course_wide`.
    pub number: i32,
}

/// A course's numbering mode and the numbers of its numbered exercises, in material order. Empty
/// when the mode is `off`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CourseExerciseNumbers {
    pub exercise_numbering: ExerciseNumbering,
    pub numbers: Vec<ExerciseNumber>,
}

impl CourseExerciseNumbers {
    pub fn get(&self, exercise_id: Uuid) -> Option<&ExerciseNumber> {
        self.numbers
            .iter()
            .find(|number| number.exercise_id == exercise_id)
    }

    /// The exercise's number as people read it: `3.2` per chapter, `17` course-wide.
    pub fn label(&self, exercise_id: Uuid) -> Option<String> {
        let number = self.get(exercise_id)?;
        match self.exercise_numbering {
            ExerciseNumbering::PerChapter => {
                Some(format!("{}.{}", number.chapter_number, number.number))
            }
            ExerciseNumbering::CourseWide => Some(number.number.to_string()),
            ExerciseNumbering::Off => None,
        }
    }
}

/// The course's exercise numbers under its own numbering setting.
pub async fn get_course_exercise_numbers(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<CourseExerciseNumbers> {
    let course = crate::courses::get_course(conn, course_id).await?;
    get_exercise_numbers(conn, course_id, course.exercise_numbering).await
}

/// The course's exercise numbers under `exercise_numbering`.
///
/// Every exercise counts whatever its type, including those on hidden pages and in chapters not
/// open yet, so the numbers are the same for every user. Exercises without a chapter, in a deleted
/// chapter or on a deleted page get none. Material order is chapter number, page order, position on
/// the page, then exercise id.
pub async fn get_exercise_numbers(
    conn: &mut PgConnection,
    course_id: Uuid,
    exercise_numbering: ExerciseNumbering,
) -> ModelResult<CourseExerciseNumbers> {
    if exercise_numbering == ExerciseNumbering::Off {
        return Ok(CourseExerciseNumbers {
            exercise_numbering,
            numbers: Vec::new(),
        });
    }
    let rows = sqlx::query!(
        r#"
SELECT e.id AS exercise_id,
  c.chapter_number,
  ROW_NUMBER() OVER (
    PARTITION BY c.id
    ORDER BY p.order_number,
      e.order_number,
      e.id
  ) AS "number_in_chapter!",
  ROW_NUMBER() OVER (
    ORDER BY c.chapter_number,
      p.order_number,
      e.order_number,
      e.id
  ) AS "number_in_course!"
FROM exercises AS e
  JOIN chapters AS c ON c.id = e.chapter_id
  AND c.course_id = e.course_id
  AND c.deleted_at IS NULL
  JOIN pages AS p ON p.id = e.page_id
  AND p.deleted_at IS NULL
WHERE e.course_id = $1
  AND e.deleted_at IS NULL
ORDER BY "number_in_course!"
"#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    let numbers = rows
        .into_iter()
        .map(|row| {
            let number = match exercise_numbering {
                ExerciseNumbering::CourseWide => row.number_in_course,
                _ => row.number_in_chapter,
            };
            Ok(ExerciseNumber {
                exercise_id: row.exercise_id,
                chapter_number: row.chapter_number,
                number: i32::try_from(number)?,
            })
        })
        .collect::<ModelResult<Vec<_>>>()?;
    Ok(CourseExerciseNumbers {
        exercise_numbering,
        numbers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    async fn add_chapter(
        conn: &mut PgConnection,
        course: Uuid,
        course_module: Uuid,
        user: Uuid,
        chapter_number: i32,
    ) -> Uuid {
        crate::library::content_management::create_new_chapter(
            conn,
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: format!("chapter {chapter_number}"),
                color: None,
                course_id: course,
                chapter_number,
                front_page_id: None,
                deadline: None,
                opens_at: Some(Utc::now() + chrono::Duration::days(30)),
                course_module_id: Some(course_module),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap()
        .0
        .id
    }

    async fn add_page(
        conn: &mut PgConnection,
        course: Uuid,
        chapter: Uuid,
        user: Uuid,
        url_path: &str,
        hidden: bool,
    ) -> Uuid {
        crate::pages::insert_page(
            conn,
            crate::pages::NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: url_path.to_string(),
                title: url_path.to_string(),
                course_id: Some(course),
                exam_id: None,
                chapter_id: Some(chapter),
                front_page_of_chapter_id: None,
                content_search_language: None,
                hidden,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap()
        .id
    }

    async fn add_exercise(
        conn: &mut PgConnection,
        course: Uuid,
        page: Uuid,
        chapter: Uuid,
        order_number: i32,
    ) -> Uuid {
        crate::exercises::insert(
            conn,
            PKeyPolicy::Generate,
            course,
            "exercise",
            page,
            chapter,
            order_number,
        )
        .await
        .unwrap()
    }

    /// Chapter 1 (the fixture's): page A with `a0`, `a1`; a hidden page B with `b0`. Chapter 2,
    /// not open yet: page C with `c0`.
    struct Course {
        id: Uuid,
        a0: Uuid,
        a1: Uuid,
        b0: Uuid,
        c0: Uuid,
    }

    macro_rules! numbered_course {
        ($tx:ident) => {{
            insert_data!(tx: $tx; :user, :org, :course, instance: _instance, :course_module, :chapter, :page);
            let a1 = add_exercise($tx.as_mut(), course, page, chapter, 1).await;
            let a0 = add_exercise($tx.as_mut(), course, page, chapter, 0).await;
            let hidden_page = add_page($tx.as_mut(), course, chapter, user, "/hidden", true).await;
            let b0 = add_exercise($tx.as_mut(), course, hidden_page, chapter, 0).await;
            let chapter_2 = add_chapter($tx.as_mut(), course, course_module.id, user, 2).await;
            let page_c = add_page($tx.as_mut(), course, chapter_2, user, "/c", false).await;
            let c0 = add_exercise($tx.as_mut(), course, page_c, chapter_2, 0).await;
            (
                Course {
                    id: course,
                    a0,
                    a1,
                    b0,
                    c0,
                },
                user,
            )
        }};
    }

    fn numbers_of(numbers: &CourseExerciseNumbers) -> Vec<(Uuid, i32, i32)> {
        numbers
            .numbers
            .iter()
            .map(|n| (n.exercise_id, n.chapter_number, n.number))
            .collect()
    }

    #[tokio::test]
    async fn per_chapter_counts_hidden_pages_and_unopened_chapters() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::PerChapter)
            .await
            .unwrap();
        assert_eq!(
            numbers_of(&numbers),
            vec![
                (course.a0, 1, 1),
                (course.a1, 1, 2),
                (course.b0, 1, 3),
                (course.c0, 2, 1)
            ]
        );
        assert_eq!(numbers.label(course.b0).as_deref(), Some("1.3"));
    }

    #[tokio::test]
    async fn course_wide_counts_across_chapters() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::CourseWide)
            .await
            .unwrap();
        assert_eq!(
            numbers_of(&numbers),
            vec![
                (course.a0, 1, 1),
                (course.a1, 1, 2),
                (course.b0, 1, 3),
                (course.c0, 2, 4)
            ]
        );
        assert_eq!(numbers.label(course.c0).as_deref(), Some("4"));
    }

    #[tokio::test]
    async fn off_numbers_nothing() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::Off)
            .await
            .unwrap();
        assert!(numbers.numbers.is_empty());
        assert_eq!(numbers.label(course.a0), None);
    }

    #[tokio::test]
    async fn the_courses_own_setting_is_used() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        sqlx::query("UPDATE courses SET exercise_numbering = 'course_wide' WHERE id = $1")
            .bind(course.id)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let numbers = get_course_exercise_numbers(tx.as_mut(), course.id)
            .await
            .unwrap();
        assert_eq!(numbers.exercise_numbering, ExerciseNumbering::CourseWide);
        assert_eq!(numbers.label(course.c0).as_deref(), Some("4"));
    }

    #[tokio::test]
    async fn deleted_exercises_pages_and_chapters_are_not_counted() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        sqlx::query("UPDATE exercises SET deleted_at = now() WHERE id = $1")
            .bind(course.a0)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        sqlx::query(
            "UPDATE pages SET deleted_at = now() WHERE id = (SELECT page_id FROM exercises WHERE id = $1)",
        )
        .bind(course.b0)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        sqlx::query(
            "UPDATE chapters SET deleted_at = now() WHERE id = (SELECT chapter_id FROM exercises WHERE id = $1)",
        )
        .bind(course.c0)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::CourseWide)
            .await
            .unwrap();
        assert_eq!(numbers_of(&numbers), vec![(course.a1, 1, 1)]);
    }

    #[tokio::test]
    async fn exercises_without_a_chapter_get_no_number() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        sqlx::query("UPDATE exercises SET chapter_id = NULL WHERE id = $1")
            .bind(course.a0)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::PerChapter)
            .await
            .unwrap();
        assert_eq!(numbers.get(course.a0), None);
        assert_eq!(numbers.label(course.a1).as_deref(), Some("1.1"));
    }

    /// Ties in page position are broken by exercise id, so the order is total.
    #[tokio::test]
    async fn exercises_in_the_same_position_are_ordered_by_id() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let (course, _) = numbered_course!(tx);
        sqlx::query("UPDATE exercises SET order_number = 0 WHERE id = $1")
            .bind(course.a1)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let numbers = get_exercise_numbers(tx.as_mut(), course.id, ExerciseNumbering::PerChapter)
            .await
            .unwrap();
        let (first, second) = if course.a0 < course.a1 {
            (course.a0, course.a1)
        } else {
            (course.a1, course.a0)
        };
        assert_eq!(numbers.get(first).map(|n| n.number), Some(1));
        assert_eq!(numbers.get(second).map(|n| n.number), Some(2));
    }
}
