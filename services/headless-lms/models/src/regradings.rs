use crate::{
    exercise_task_gradings::{self, ExerciseTaskGrading, UserPointsUpdateStrategy},
    exercise_task_regrading_submissions, exercise_task_submissions,
    exercises::GradingProgress,
    prelude::*,
};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, Serialize, ToSchema)]

pub struct Regrading {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub regrading_started_at: Option<DateTime<Utc>>,
    pub regrading_completed_at: Option<DateTime<Utc>>,
    pub total_grading_progress: GradingProgress,
    pub error_message: Option<String>,
    pub user_points_update_strategy: UserPointsUpdateStrategy,
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]

pub struct NewRegrading {
    user_points_update_strategy: UserPointsUpdateStrategy,
    ids: Vec<Uuid>,
    id_type: NewRegradingIdType,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]

pub enum NewRegradingIdType {
    ExerciseTaskSubmissionId,
    ExerciseId,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]

pub struct RegradingInfo {
    pub regrading: Regrading,
    pub submission_infos: Vec<RegradingSubmissionInfo>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]

pub struct RegradingSubmissionInfo {
    pub exercise_task_submission_id: Uuid,
    pub grading_before_regrading: ExerciseTaskGrading,
    pub grading_after_regrading: Option<ExerciseTaskGrading>,
}

pub async fn insert(
    conn: &mut PgConnection,
    user_points_update_strategy: UserPointsUpdateStrategy,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO regradings (user_points_update_strategy)
VALUES ($1)
RETURNING *
        ",
        user_points_update_strategy as UserPointsUpdateStrategy
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

/// Creates a new regrading for the exercise task submission ids supplied as arguments.
pub async fn insert_and_create_regradings(
    conn: &mut PgConnection,
    new_regrading: NewRegrading,
    user_id: Uuid,
) -> ModelResult<Uuid> {
    let mut tx = conn.begin().await?;
    info!("Creating a new regrading.");
    let res = sqlx::query!(
        "
INSERT INTO regradings (user_points_update_strategy, user_id)
VALUES ($1, $2)
RETURNING *
        ",
        new_regrading.user_points_update_strategy as UserPointsUpdateStrategy,
        user_id
    )
    .fetch_one(&mut *tx)
    .await?;

    let exercise_task_submission_ids = match new_regrading.id_type {
        NewRegradingIdType::ExerciseTaskSubmissionId => new_regrading.ids,
        NewRegradingIdType::ExerciseId => {
            let mut ids = Vec::new();
            for id in new_regrading.ids {
                let exercise = crate::exercises::get_by_id(&mut tx, id).await?;
                let submission_ids = if exercise.exam_id.is_some() {
                    // On exams only the last submission is considered.
                    // That's why we will only regrade those.
                    exercise_task_submissions::get_latest_submission_ids_by_exercise_id(
                        &mut tx,
                        exercise.id,
                    )
                    .await?
                } else {
                    exercise_task_submissions::get_ids_by_exercise_id(&mut tx, exercise.id).await?
                };
                ids.extend(submission_ids);
            }
            ids
        }
    };

    // No exercise service can grade these, so the regrading would never complete.
    let includes_lti_exercises = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM exercise_task_submissions ets
      JOIN exercise_slide_submissions ess ON ess.id = ets.exercise_slide_submission_id
      JOIN exercises e ON e.id = ess.exercise_id
    WHERE ets.id = ANY($1)
      AND e.uses_lti_tool
  ) AS "exists!"
        "#,
        &exercise_task_submission_ids
    )
    .fetch_one(&mut *tx)
    .await?;
    if includes_lti_exercises {
        return Err(model_err!(
            InvalidRequest,
            "Exercises of external tools cannot be regraded.".to_string()
        ));
    }

    info!(
        "Adding {:?} exercise task submissions to the regrading.",
        exercise_task_submission_ids.len()
    );
    for id in &exercise_task_submission_ids {
        let exercise_task_submission =
            exercise_task_submissions::get_grading_ref(&mut tx, *id).await?;
        if exercise_task_submission.deleted_at.is_some() {
            warn!(
                "Skipping regrading of deleted exercise task submission {:?}",
                id
            );
            continue;
        }
        let grading_before_regrading_id = exercise_task_submission
            .exercise_task_grading_id
            .ok_or_else(|| {
                ModelError::new(
                    ModelErrorType::PreconditionFailed,
                    "One of the submissions to be regraded has not been graded yet.".to_string(),
                    None,
                )
            })?;
        let _etrs = exercise_task_regrading_submissions::insert(
            &mut tx,
            PKeyPolicy::Generate,
            res.id,
            *id,
            grading_before_regrading_id,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(res.id)
}

pub async fn get_regrading_info_by_id(
    conn: &mut PgConnection,
    regrading_id: Uuid,
) -> ModelResult<RegradingInfo> {
    let regrading = get_by_id(&mut *conn, regrading_id).await?;
    let etrs =
        exercise_task_regrading_submissions::get_regrading_submissions(&mut *conn, regrading_id)
            .await?;
    let mut grading_id_to_grading =
        exercise_task_gradings::get_new_and_old_exercise_task_gradings_by_regrading_id(
            &mut *conn,
            regrading_id,
        )
        .await?;
    let submission_infos = etrs
        .iter()
        .map(|e| -> ModelResult<_> {
            Ok(RegradingSubmissionInfo {
                exercise_task_submission_id: e.exercise_task_submission_id,
                grading_before_regrading: grading_id_to_grading
                    .remove(&e.grading_before_regrading)
                    .ok_or_else(|| {
                        ModelError::new(
                            ModelErrorType::Generic,
                            "Grading before regrading not found".to_string(),
                            None,
                        )
                    })?,
                grading_after_regrading: e
                    .grading_after_regrading
                    .and_then(|gar| grading_id_to_grading.remove(&gar)),
            })
        })
        .collect::<ModelResult<Vec<_>>>()?;
    Ok(RegradingInfo {
        regrading,
        submission_infos,
    })
}

pub async fn get_all_paginated(
    conn: &mut PgConnection,
    pagination: Pagination,
) -> ModelResult<Vec<Regrading>> {
    let res = sqlx::query_as!(
        Regrading,
        r#"
SELECT *
FROM regradings
WHERE deleted_at IS NULL
ORDER BY regradings.created_at
LIMIT $1 OFFSET $2;
"#,
        pagination.limit(),
        pagination.offset()
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_all_count(conn: &mut PgConnection) -> ModelResult<i64> {
    let res = sqlx::query!(
        "
SELECT COUNT(*) as count
from regradings
WHERE deleted_at IS NULL;
"
    )
    .fetch_one(conn)
    .await?;
    Ok(res.count.unwrap_or(0))
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<Regrading> {
    let res = sqlx::query_as!(
        Regrading,
        r#"
SELECT *
FROM regradings
WHERE id = $1
"#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_uncompleted_regradings_and_mark_as_started(
    conn: &mut PgConnection,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query!(
        r#"
UPDATE regradings
SET regrading_started_at = CASE
    WHEN regrading_started_at IS NULL THEN now()
    ELSE regrading_started_at
  END
WHERE regrading_completed_at IS NULL
  AND deleted_at IS NULL
RETURNING *
"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| r.id)
    .collect();

    Ok(res)
}

pub async fn set_total_grading_progress(
    conn: &mut PgConnection,
    regrading_id: Uuid,
    progress: GradingProgress,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE regradings
SET total_grading_progress = $1
WHERE id = $2
",
        progress as GradingProgress,
        regrading_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn complete_regrading(conn: &mut PgConnection, regrading_id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE regradings
SET regrading_completed_at = now(),
  total_grading_progress = 'fully-graded'
WHERE id = $1
",
        regrading_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn set_error_message(
    conn: &mut PgConnection,
    regrading_id: Uuid,
    error_message: &str,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE regradings
SET error_message = $1
WHERE id = $2
",
        error_message,
        regrading_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::grading::{self, ExternalScore};
    use crate::test_helper::*;

    #[tokio::test]
    async fn lti_exercises_cannot_be_regraded() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let conn: &mut PgConnection = tx.as_mut();
        use_lti_tool_in_exercise(conn, exercise).await;
        let row = crate::exercises::get_by_id(conn, exercise).await.unwrap();
        let score = ExternalScore {
            fraction: Some(1.0),
            comment: None,
            raw: serde_json::Value::Null,
        };
        grading::apply_external_score(conn, &row, user, &score)
            .await
            .unwrap();
        let submissions = exercise_task_submissions::get_ids_by_exercise_id(conn, exercise)
            .await
            .unwrap();
        assert_eq!(submissions.len(), 1);

        for (ids, id_type) in [
            (vec![exercise], NewRegradingIdType::ExerciseId),
            (submissions, NewRegradingIdType::ExerciseTaskSubmissionId),
        ] {
            let regrading = NewRegrading {
                user_points_update_strategy:
                    UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
                ids,
                id_type,
            };
            let error = insert_and_create_regradings(conn, regrading, user)
                .await
                .unwrap_err();
            assert!(matches!(error.error_type(), ModelErrorType::InvalidRequest));
        }
    }
}
