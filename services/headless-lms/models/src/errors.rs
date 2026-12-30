use crate::prelude::*;
use headless_lms_utils::error_identifier::{
    calculate_error_grouping_identifier, calculate_exact_error_identifier, normalize_message,
    normalize_stack_trace,
};
use rand::RngExt;
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "error_source", rename_all = "snake_case")]
pub enum ErrorSource {
    Backend,
    Frontend,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ErrorVariant {
    pub id: Uuid,
    pub service: String,
    pub exact_error_identifier: String,
    pub error_grouping_identifier: String,
    pub error_source: ErrorSource,
    pub example_message: String,
    pub example_stack_trace: Option<String>,
    pub normalized_message: String,
    pub normalized_stack_trace: Option<String>,
    pub occurrence_count: i32,
    pub last_seen_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct NewErrorReport {
    pub service: String,
    pub error_source: Option<ErrorSource>,
    pub message: String,
    pub stack_trace: Option<String>,
    pub path: Option<String>,
    pub app_version: Option<String>,
    pub details: Option<serde_json::Value>,
}

/**
Stable reason for an API error. The server includes it as `message_key` in the canonical error response.
Controllers use default keys from `error_type_and_default_message_key` for broad error types and can
attach a more specific key with `with_message_key`. Clients can use the key for a localized error notice
and error-specific behavior, independent of the human-readable message.
*/

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageKey {
    InternalError,
    ValidationError,
    ObsoleteClient,
    NotFound,
    Conflict,
    RateLimited,
    Unauthorized,
    Forbidden,
    OauthError,
    // BadRequest errors
    CourseSlugAlreadyTaken,
    ForeignKeyViolation {
        constraint: Option<String>,
        table: Option<String>,
    },
    DatabaseConstraint {
        constraint: String,
    },
    ValidationErrorWithCmsAnchorBlockId {
        block_id: Uuid,
    },
    /// The user is not enrolled on the course the requested exercise belongs to.
    NotEnrolled,
    /// The exercise's deadline, or its chapter's, has passed.
    DeadlinePassed,
    /// The user has used every try the exercise allows.
    OutOfTries,
    /// A submission named a file that was uploaded but has since been reaped.
    UploadExpired,
    /// A submission named a file the host has no upload record of for this exercise and user.
    UnknownUpload,
    /// A submission named the same uploaded file more than once.
    DuplicateUpload,
    /// The user has stored as many pastes of the exercise as anyone may keep.
    PasteLimitReached,
    /// The user has stored too many pastes of the exercise recently; `Retry-After` says when to retry.
    PasteRateLimited,
    /// The user has created too many share links recently; `Retry-After` says when to retry.
    ShareRateLimited,
    /// The answer is for a slide other than the one the user was given to answer.
    WrongExerciseSlide,
    /// Another account already uses the email address.
    EmailAlreadyUsedByAnotherAccount,
    /// The mooc.fi course already has a live target.
    ExternalCreditTargetMoocfiCourseTaken,
    /// The mooc.fi target already has a live code with this course code.
    ExternalCreditTargetCourseCodeTaken,
    /// A mooc.fi target with completions cannot be moved to another mooc.fi course.
    ExternalCreditTargetMoocfiCourseFixed,
    /// A code's prerequisite needs a higher completion tier than the code itself.
    ExternalCreditTargetCodePrerequisiteTierAbove,
    /// The prerequisites of a mooc.fi target's codes lead round in a circle.
    ExternalCreditTargetCodePrerequisitesCircular,
    /// A save named a version of the record that is no longer the latest.
    StaleVersion,
    /// The form's proof-of-work solution was missing, wrong, expired or already used.
    FormVerificationFailed,
    /// An answer was sent without the solved proof-of-work challenge it needs.
    AnswerProofMissing,
    /// An answer's proof-of-work solution was malformed, wrong, expired, for another user or
    /// exercise, or already used. Fetch a new challenge.
    AnswerProofInvalid,
    /// An answer's proof-of-work challenge was issued at a lower difficulty than sending answers
    /// now takes. Fetch a new challenge and send the answer again.
    AnswerProofStale,
    /// An answer names an upload made with a proof-of-work challenge that the answer does not
    /// spend and that no other stored answer has spent.
    UploadAwaitsAnswerProof,
    /// The AI could not draft the texts of a course created from a course design plan, so no
    /// course was created.
    CourseDraftingFailed,
    // Unauthorized errors
    AuthenticationRequiredForExamExercise,
    ResponseValidationError,
    // Sisu errors
    InvalidCourseCode,
    GenericSisuError,
    SisuResourceNotFound,
    // Forbidden errors
    /// The exercise's chapter has not opened yet.
    ChapterNotOpenYet,
    /// Chapter locking keeps the chapter closed until the previous ones are completed.
    ChapterNotUnlockedYet,
    /// The user has completed and locked the chapter.
    ChapterCompletedAndLocked,
    /// The user's exercise state takes no more answers, though the chapter may be open again.
    ExerciseLocked,
    /// The access token does not grant the scope the route needs.
    InsufficientScope,
    /// The user may not view the course, exercise or submission.
    NoAccess,
    /// The user does not yet have the share of the chapter's points needed to mark it done.
    ChapterPointsRequirementNotMet,
    // Chapter unlock refusals, listing what the teacher has to change
    ChaptersOpenByPointsWithTeacherReviewedExercises {
        exercises: Vec<crate::courses::ChapterUnlockConflict>,
    },
    ChapterDoneRequiresPointsWithTeacherReviewedExercises {
        exercises: Vec<crate::courses::ChapterUnlockConflict>,
    },
    TeacherReviewedExercisesInPointsCourse {
        exercises: Vec<crate::courses::ChapterUnlockConflict>,
    },
    /// `None` names the default module.
    ModulesWithoutChapterUnlockPointsPercentage {
        module_names: Vec<Option<String>>,
    },
}

/// Inserts one error occurrence and upserts its variant in a single transaction.
/// The variant service is treated as immutable after creation; any future service
/// rename must update both error_variants.service and related error_occurrences.service
/// in the same transaction.
pub async fn insert(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    report: &NewErrorReport,
) -> ModelResult<Uuid> {
    let service = report.service.trim();
    if service.is_empty() {
        return Err(model_err!(
            InvalidRequest,
            "service must not be empty".to_string()
        ));
    }

    let error_source = report.error_source.unwrap_or(ErrorSource::Frontend);
    let error_source_str = match error_source {
        ErrorSource::Frontend => "frontend",
        ErrorSource::Backend => "backend",
    };

    let normalized_message = normalize_message(&report.message);
    let normalized_stack_trace = report.stack_trace.as_deref().map(normalize_stack_trace);

    let exact_error_identifier = calculate_exact_error_identifier(
        service,
        error_source_str,
        &normalized_message,
        normalized_stack_trace.as_deref(),
    );
    let error_grouping_identifier =
        calculate_error_grouping_identifier(service, error_source_str, &normalized_message);

    let mut tx = conn.begin().await?;
    let variant_id = sqlx::query!(
        r#"
INSERT INTO error_variants (
    id,
    service,
    exact_error_identifier,
    error_grouping_identifier,
    error_source,
    example_message,
    example_stack_trace,
    normalized_message,
    normalized_stack_trace
)
VALUES (uuid_generate_v4(), $1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (service, exact_error_identifier, deleted_at) DO UPDATE SET
    deleted_at = NULL,
    resolved_at = NULL,
    occurrence_count = error_variants.occurrence_count + 1,
    last_seen_at = now(),
    updated_at = now()
RETURNING *
        "#,
        service,
        exact_error_identifier,
        error_grouping_identifier,
        error_source as ErrorSource,
        report.message,
        report.stack_trace,
        normalized_message,
        normalized_stack_trace
    )
    .fetch_one(&mut *tx)
    .await?
    .id;

    let occurrence_id = Uuid::new_v4();
    sqlx::query!(
        "
INSERT INTO error_occurrences (id, error_variant_id, service, user_id, path, app_version, details)
VALUES ($1, $2, $3, $4, $5, $6, $7)
        ",
        occurrence_id,
        variant_id,
        service,
        user_id,
        report.path,
        report.app_version,
        report.details
    )
    .execute(&mut *tx)
    .await?;

    let service_consistent = sqlx::query_scalar!(
        r#"
SELECT EXISTS(
    SELECT 1
    FROM error_occurrences o
    JOIN error_variants v ON v.id = o.error_variant_id
    WHERE o.id = $1
      AND o.service = v.service
) AS "exists!"
        "#,
        occurrence_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if !service_consistent {
        return Err(model_err!(
            Generic,
            "error occurrence service must match variant service".to_string()
        ));
    }

    tx.commit().await?;

    Ok(variant_id)
}

/// Reports aren't worth adding to the pool pressure of the outage they may be reporting.
const BEST_EFFORT_ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(250);

/// [`insert`] for a report that must never affect its caller: a failure to get a connection quickly
/// or to insert is only logged.
pub async fn insert_best_effort(pool: &PgPool, report: &NewErrorReport) {
    let mut conn = match tokio::time::timeout(BEST_EFFORT_ACQUIRE_TIMEOUT, pool.acquire()).await {
        Ok(Ok(conn)) => conn,
        Ok(Err(err)) => {
            warn!(service = %report.service, error = %err, "Error report skipped: could not acquire a connection");
            return;
        }
        Err(_) => {
            warn!(service = %report.service, "Error report skipped: timed out acquiring a connection");
            return;
        }
    };
    if let Err(err) = insert(&mut conn, None, report).await {
        debug!(service = %report.service, error = %err, "Error report insert failed");
    }
}

pub async fn get_all_variants(
    conn: &mut PgConnection,
    pagination: Pagination,
) -> ModelResult<Vec<ErrorVariant>> {
    let res = sqlx::query!(
        r#"
SELECT
    *
FROM error_variants
WHERE deleted_at IS NULL
ORDER BY last_seen_at DESC
LIMIT $1 OFFSET $2
        "#,
        pagination.limit(),
        pagination.offset()
    )
    .map(|r| ErrorVariant {
        id: r.id,
        service: r.service,
        exact_error_identifier: r.exact_error_identifier,
        error_grouping_identifier: r.error_grouping_identifier,
        error_source: r.error_source,
        example_message: r.example_message,
        example_stack_trace: r.example_stack_trace,
        normalized_message: r.normalized_message,
        normalized_stack_trace: r.normalized_stack_trace,
        occurrence_count: r.occurrence_count,
        last_seen_at: r.last_seen_at,
        resolved_at: r.resolved_at,
        created_at: r.created_at,
        updated_at: r.updated_at,
        deleted_at: r.deleted_at,
    })
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn delete_expired(conn: &mut PgConnection) -> ModelResult<()> {
    use std::collections::HashSet;

    let mut tx = conn.begin().await?;
    let deleted_variant_ids = sqlx::query!(
        r#"
UPDATE error_occurrences
SET deleted_at = now()
WHERE created_at < now() - interval '2 months'
  AND deleted_at IS NULL
RETURNING *
        "#
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| r.error_variant_id)
    .collect::<HashSet<_>>()
    .into_iter()
    .collect::<Vec<_>>();

    // Benign race: a concurrent insert between DELETE and this UPDATE can briefly skew aggregates.
    sqlx::query!(
        r#"
UPDATE error_variants v
SET
    occurrence_count = (
        SELECT COUNT(*)::int
        FROM error_occurrences
        WHERE error_variant_id = v.id
          AND deleted_at IS NULL
    ),
    last_seen_at = COALESCE(
        (
            SELECT MAX(created_at)
            FROM error_occurrences
            WHERE error_variant_id = v.id
              AND deleted_at IS NULL
        ),
        v.created_at
    ),
    updated_at = now()
WHERE v.id = ANY($1)
        "#,
        &deleted_variant_ids
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn maybe_delete_expired(conn: &mut PgConnection) -> ModelResult<()> {
    if rand::rng().random_range(1..=1000) == 1 {
        info!("Cleaning up expired errors");
        delete_expired(conn).await?;
    }
    Ok(())
}
