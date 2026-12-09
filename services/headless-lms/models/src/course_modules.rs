use std::{collections::HashMap, ops::RangeInclusive};

use headless_lms_utils::numbers::f32_to_hundredths;
use itertools::multiunzip;
use utoipa::ToSchema;

use crate::{
    chapters,
    entity_history::{self, HistoryAuthor},
    error::missing_model_error,
    library::chapter_unlocking,
    library::entity_snapshots::ModuleSnapshot,
    library::entity_snapshots::{ContentEntityType, EntityKey},
    prelude::*,
};

/// The subset of `course_modules` columns [`CourseModule`] is built from; the credit-registration
/// ones are read through [`CourseModuleCreditRegistrationConfig`], hence no `SELECT *` here.
struct CourseModulesSchema {
    id: Uuid,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    name: Option<String>,
    course_id: Uuid,
    order_number: i32,
    copied_from: Option<Uuid>,
    uh_course_code: Option<String>,
    completion_method: CompletionMethod,
    automatic_completion_number_of_exercises_attempted_treshold: Option<i32>,
    automatic_completion_number_of_points_treshold: Option<i32>,
    exam_requirement: ExamRequirement,
    exam_location_description: Option<String>,
    completion_registration_link_override: Option<String>,
    ects_credits: Option<f32>,
    certification_enabled: bool,
    credit_registration_route: CreditRegistrationRoute,
    ending_questions_required: bool,
    chapter_unlock_points_percentage: Option<i32>,
    requirement_scope: RequirementScope,
    chapter_points_percentage_threshold: Option<i32>,
    chapter_exercises_attempted_percentage_threshold: Option<i32>,
}
/// Like [CourseModulesSchema], but the completion method and its thresholds are collapsed into
/// `completion_policy`.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseModule {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub name: Option<String>,
    pub course_id: Uuid,
    pub order_number: i32,
    pub copied_from: Option<Uuid>,
    pub uh_course_code: Option<String>,
    pub completion_policy: CompletionPolicy,
    pub exam_requirement: ExamRequirement,
    /// Where the exam is held, when `exam_requirement` is [`ExamRequirement::Elsewhere`].
    pub exam_location_description: Option<String>,
    /// If set, use this link rather than the default one when registering course completions.
    pub completion_registration_link_override: Option<String>,
    pub ects_credits: Option<f32>,
    pub certification_enabled: bool,
    pub credit_registration_route: CreditRegistrationRoute,
    pub ending_questions_required: bool,
    /// Percentage of a chapter's points a student needs before the chapters after it open (or
    /// before they may lock it); `None` means no points requirement. Chapters can override it.
    pub chapter_unlock_points_percentage: Option<i32>,
}

impl CourseModule {
    pub fn new(id: Uuid, course_id: Uuid) -> Self {
        Self {
            id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            deleted_at: None,
            name: None,
            course_id,
            order_number: 0,
            copied_from: None,
            uh_course_code: None,
            completion_policy: CompletionPolicy::NotDecided,
            exam_requirement: ExamRequirement::None,
            exam_location_description: None,
            completion_registration_link_override: None,
            ects_credits: None,
            certification_enabled: false,
            credit_registration_route: CreditRegistrationRoute::Platform,
            ending_questions_required: false,
            chapter_unlock_points_percentage: None,
        }
    }
    pub fn set_timestamps(
        mut self,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Self {
        self.created_at = created_at;
        self.updated_at = updated_at;
        self.deleted_at = deleted_at;
        self
    }

    /// order_number == 0 in and only if name == None
    pub fn set_name_and_order_number(mut self, name: Option<String>, order_number: i32) -> Self {
        self.name = name;
        self.order_number = order_number;
        self
    }

    pub fn set_completion_policy(mut self, completion_policy: CompletionPolicy) -> Self {
        self.completion_policy = completion_policy;
        self
    }

    pub fn set_registration_info(
        mut self,
        uh_course_code: Option<String>,
        ects_credits: Option<f32>,
        completion_registration_link_override: Option<String>,
    ) -> Self {
        self.uh_course_code = uh_course_code;
        self.ects_credits = ects_credits;
        self.completion_registration_link_override = completion_registration_link_override;
        self
    }

    pub fn set_certification_enabled(mut self, certification_enabled: bool) -> Self {
        self.certification_enabled = certification_enabled;
        self
    }

    pub fn set_ending_questions_required(mut self, required: bool) -> Self {
        self.ending_questions_required = required;
        self
    }

    pub fn is_default_module(&self) -> bool {
        self.name.is_none()
    }
}

impl From<CourseModulesSchema> for CourseModule {
    fn from(schema: CourseModulesSchema) -> Self {
        let requirements = CompletionRequirements {
            course_module_id: schema.id,
            number_of_exercises_attempted_treshold: schema
                .automatic_completion_number_of_exercises_attempted_treshold,
            number_of_points_treshold: schema.automatic_completion_number_of_points_treshold,
            per_chapter: ChapterRequirements::from_columns(
                schema.requirement_scope,
                schema.chapter_points_percentage_threshold,
                schema.chapter_exercises_attempted_percentage_threshold,
            ),
        };
        let completion_policy = match schema.completion_method {
            CompletionMethod::NotDecided => CompletionPolicy::NotDecided,
            CompletionMethod::ByRequirements => CompletionPolicy::ByRequirements(requirements),
            CompletionMethod::ByExam => CompletionPolicy::ByExam(requirements),
            CompletionMethod::TeacherAdds => CompletionPolicy::TeacherAdds,
        };
        Self {
            id: schema.id,
            created_at: schema.created_at,
            updated_at: schema.updated_at,
            deleted_at: schema.deleted_at,
            name: schema.name,
            course_id: schema.course_id,
            order_number: schema.order_number,
            copied_from: schema.copied_from,
            uh_course_code: schema.uh_course_code,
            completion_policy,
            exam_requirement: schema.exam_requirement,
            exam_location_description: schema.exam_location_description,
            completion_registration_link_override: schema.completion_registration_link_override,
            ects_credits: schema.ects_credits,
            certification_enabled: schema.certification_enabled,
            credit_registration_route: schema.credit_registration_route,
            ending_questions_required: schema.ending_questions_required,
            chapter_unlock_points_percentage: schema.chapter_unlock_points_percentage,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct NewCourseModule {
    completion_policy: CompletionPolicy,
    exam_requirement: ExamRequirement,
    exam_location_description: Option<String>,
    completion_registration_link_override: Option<String>,
    course_id: Uuid,
    ects_credits: Option<f32>,
    name: Option<String>,
    order_number: i32,
    uh_course_code: Option<String>,
    credit_registration_route: CreditRegistrationRoute,
    ending_questions_required: bool,
    chapter_unlock_points_percentage: Option<i32>,
}

impl NewCourseModule {
    pub fn new(course_id: Uuid, name: Option<String>, order_number: i32) -> Self {
        Self {
            completion_policy: CompletionPolicy::NotDecided,
            exam_requirement: ExamRequirement::None,
            exam_location_description: None,
            completion_registration_link_override: None,
            course_id,
            ects_credits: None,
            name,
            order_number,
            uh_course_code: None,
            credit_registration_route: CreditRegistrationRoute::Platform,
            ending_questions_required: false,
            chapter_unlock_points_percentage: None,
        }
    }

    pub fn new_course_default(course_id: Uuid) -> Self {
        Self::new(course_id, None, 0)
    }

    /// The module this creates, as a snapshot under `id`.
    pub(crate) fn into_snapshot(self, id: Uuid) -> ModuleSnapshot {
        ModuleSnapshot {
            id,
            course_id: self.course_id,
            name: self.name,
            order_number: self.order_number,
            completion_policy: self.completion_policy,
            exam_requirement: self.exam_requirement,
            exam_location_description: self.exam_location_description,
            certification_enabled: false,
            uh_course_code: self.uh_course_code,
            ects_credits: self.ects_credits,
            completion_registration_link_override: self.completion_registration_link_override,
            credit_registration_route: self.credit_registration_route,
            chapter_unlock_points_percentage: self.chapter_unlock_points_percentage,
        }
    }

    pub fn set_uh_course_code(mut self, uh_course_code: Option<String>) -> Self {
        self.uh_course_code = uh_course_code;
        self
    }

    pub fn set_credit_registration_route(
        mut self,
        credit_registration_route: CreditRegistrationRoute,
    ) -> Self {
        self.credit_registration_route = credit_registration_route;
        self
    }

    pub fn set_exam_requirement(
        mut self,
        exam_requirement: ExamRequirement,
        exam_location_description: Option<String>,
    ) -> Self {
        self.exam_requirement = exam_requirement;
        self.exam_location_description = exam_location_description;
        self
    }

    pub fn set_completion_policy(mut self, completion_policy: CompletionPolicy) -> Self {
        self.completion_policy = completion_policy;
        self
    }

    pub fn set_completion_registration_link_override(
        mut self,
        completion_registration_link_override: Option<String>,
    ) -> Self {
        self.completion_registration_link_override = completion_registration_link_override;
        self
    }

    pub fn set_ects_credits(mut self, ects_credits: Option<f32>) -> Self {
        self.ects_credits = ects_credits;
        self
    }

    /// Sets the share of a chapter's points that opens the next chapter, `None` for the course default.
    pub fn set_chapter_unlock_points_percentage(
        mut self,
        chapter_unlock_points_percentage: Option<i32>,
    ) -> Self {
        self.chapter_unlock_points_percentage = chapter_unlock_points_percentage;
        self
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct NewModule {
    name: String,
    order_number: i32,
    chapters: Vec<Uuid>,
    uh_course_code: Option<String>,
    ects_credits: Option<f32>,
    completion_policy: CompletionPolicy,
    exam_requirement: ExamRequirement,
    exam_location_description: Option<String>,
    completion_registration_link_override: Option<String>,
    credit_registration_route: CreditRegistrationRoute,
    /// Percentage of a chapter's points needed to open the chapters after it; `null` sets no
    /// requirement. Per-chapter completion percentages travel in `completion_policy`.
    #[schema(required = true)]
    chapter_unlock_points_percentage: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ModifiedModule {
    id: Uuid,
    name: Option<String>,
    order_number: i32,
    uh_course_code: Option<String>,
    ects_credits: Option<f32>,
    completion_policy: CompletionPolicy,
    exam_requirement: ExamRequirement,
    exam_location_description: Option<String>,
    completion_registration_link_override: Option<String>,
    credit_registration_route: CreditRegistrationRoute,
    /// Percentage of a chapter's points needed to open the chapters after it; `null` removes the
    /// requirement, so it must be sent back unchanged to keep it. Per-chapter completion
    /// percentages travel in `completion_policy`.
    #[schema(required = true)]
    chapter_unlock_points_percentage: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CourseAuditingModuleUpdate {
    pub id: Uuid,
    pub name: Option<String>,
    pub order_number: i32,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    pub completion_registration_link_override: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ModuleUpdates {
    new_modules: Vec<NewModule>,
    deleted_modules: Vec<Uuid>,
    modified_modules: Vec<ModifiedModule>,
    moved_chapters: Vec<(Uuid, Uuid)>,
}

/// How many chapters and exercises a course module contains. Used for deciding whether the module
/// is small enough to be exempt from the minimum cheater threshold.
pub struct ModuleSizeCounts {
    pub chapters: i64,
    pub exercises: i64,
}

/// Stores a blank course code as `None` and a real one trimmed, so every reader can test for presence.
pub fn normalize_uh_course_code(uh_course_code: Option<String>) -> Option<String> {
    uh_course_code
        .map(|code| code.trim().to_owned())
        .filter(|code| !code.is_empty())
}

/// How course codes compare: trimmed and upper-cased, as `UPPER(TRIM(uh_course_code))` in SQL.
pub fn course_code_match_key(uh_course_code: &str) -> String {
    uh_course_code.trim().to_uppercase()
}

/// Whether an optional text setting, such as a course code or link, holds more than whitespace.
pub fn is_non_blank(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.trim().is_empty())
}

/// Whether this platform registers a module's completions at all: it needs a course code and the
/// [`CreditRegistrationRoute::Platform`] route. Mirrors the SQL side's
/// `TRIM(cm.uh_course_code) <> '' AND cm.credit_registration_route = 'platform'` predicates.
pub fn registers_credits(
    uh_course_code: Option<&str>,
    credit_registration_route: CreditRegistrationRoute,
) -> bool {
    credit_registration_route == CreditRegistrationRoute::Platform && is_non_blank(uh_course_code)
}

/// Per-module credit-registration configuration: the module's own fields merged with its
/// `course_module_suotar_configurations` row. Every field of that row is optional
/// here because a module with no configuration row is a valid, unconfigured module.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseModuleCreditRegistrationConfig {
    pub course_module_id: Uuid,
    pub course_id: Uuid,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    pub credit_registration_paused_at: Option<DateTime<Utc>>,
    pub credit_registration_paused_by_user_id: Option<Uuid>,
    pub credit_registration_pause_reason: Option<String>,
    pub credit_registration_config_checked_at: Option<DateTime<Utc>>,
    /// `None` means never checked, which is not the same as a failed check.
    pub credit_registration_course_code_allowed: Option<bool>,
    pub credit_registration_config_check_message: Option<String>,
    /// Whether `completion_registration_link_override` is set, which is also the enrolment link for
    /// students without a usable enrolment.
    pub credit_registration_has_enrolment_link: bool,
    pub credit_registration_route: CreditRegistrationRoute,
}

/// Whether passing a module requires an exam, and where it is held.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Type, ToSchema)]
#[sqlx(
    type_name = "course_module_exam_requirement",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum ExamRequirement {
    None,
    /// An exam linked to the course on this platform.
    Platform,
    Examinarium,
    /// Described in the module's `exam_location_description`.
    Elsewhere,
}

impl ExamRequirement {
    /// Held outside this platform, which then knows nothing about it.
    pub fn is_outside_platform(self) -> bool {
        matches!(self, Self::Examinarium | Self::Elsewhere)
    }
}

/// How students get a module's completion; [`CompletionPolicy`] is the same with its thresholds.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Default, Type, ToSchema)]
#[sqlx(
    type_name = "course_module_completion_method",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum CompletionMethod {
    /// Grants nothing until the teacher decides.
    #[default]
    NotDecided,
    ByRequirements,
    ByExam,
    TeacherAdds,
}

/// How a module's completions turn into credits.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Type, ToSchema)]
#[sqlx(
    type_name = "course_module_credit_registration_route",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum CreditRegistrationRoute {
    /// This platform registers the completions in Sisu.
    Platform,
    /// The teacher registers the credits outside this platform, e.g. straight from Examinarium.
    External,
    /// Nothing is registered anywhere.
    CertificateOnly,
}

/// Range of a module's percentages of each chapter's points or exercises: the per-chapter
/// completion requirements and the share of points that opens the next chapter.
pub const MODULE_CHAPTER_PERCENTAGE_RANGE: RangeInclusive<i32> = 1..=100;

/// Range of a chapter's overrides of its module's percentages; 0 exempts the chapter.
pub const CHAPTER_OVERRIDE_PERCENTAGE_RANGE: RangeInclusive<i32> = 0..=100;

/// Errors with `InvalidRequest` unless `percentage` is within `range`; the message names `field`.
pub fn check_percentage(
    field: &str,
    percentage: i32,
    range: &RangeInclusive<i32>,
) -> ModelResult<()> {
    if range.contains(&percentage) {
        return Ok(());
    }
    Err(model_err!(
        InvalidRequest,
        format!(
            "{field} must be between {} and {}.",
            range.start(),
            range.end()
        )
    ))
}

/// Whether a module's completion requirements count over the whole module or in every chapter.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Type, ToSchema)]
#[sqlx(
    type_name = "course_module_requirement_scope",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum RequirementScope {
    Overall,
    /// Met in every chapter with exercises, by [`ChapterRequirements`].
    PerChapter,
}

/// Thresholds of [`CompletionPolicy::ByRequirements`] and [`CompletionPolicy::ByExam`]: exact
/// counts over the whole module, or percentages per chapter when `per_chapter` is set.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CompletionRequirements {
    /// Course module associated with these requirements.
    pub course_module_id: Uuid,
    pub number_of_exercises_attempted_treshold: Option<i32>,
    pub number_of_points_treshold: Option<i32>,
    /// Set for [`RequirementScope::PerChapter`], which leaves the module-wide thresholds unset.
    /// Omitted when unset so stored snapshots of overall modules keep their digests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_chapter: Option<ChapterRequirements>,
}

/// Requirements every chapter with exercises must meet, as percentages of that chapter.
///
/// Module-wide thresholds stay absolute because a module-wide percentage shifts whenever chapters or
/// exercises are added; a per-chapter percentage stays contained to its chapter, so it is easier
/// for the teacher to reason about.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct ChapterRequirements {
    /// 1–100; chapters can override it with their completion override.
    pub points_percentage: Option<i32>,
    /// 1–100.
    pub exercises_attempted_percentage: Option<i32>,
}

impl ChapterRequirements {
    /// The requirements stored in a module's columns; `None` for [`RequirementScope::Overall`].
    fn from_columns(
        scope: RequirementScope,
        points_percentage: Option<i32>,
        exercises_attempted_percentage: Option<i32>,
    ) -> Option<Self> {
        match scope {
            RequirementScope::Overall => None,
            RequirementScope::PerChapter => Some(Self {
                points_percentage,
                exercises_attempted_percentage,
            }),
        }
    }
}

impl CompletionRequirements {
    /// Whether any threshold is set; without one, passing by requirements would pass everyone and
    /// the exam is open to everyone.
    pub fn has_any_threshold(&self) -> bool {
        self.number_of_exercises_attempted_treshold.is_some()
            || self.number_of_points_treshold.is_some()
            || self.per_chapter.as_ref().is_some_and(|chapter| {
                chapter.points_percentage.is_some()
                    || chapter.exercises_attempted_percentage.is_some()
            })
    }

    /// Shorthand for checking whether the given exercise related values pass their respective
    /// tresholds.
    pub fn passes_exercise_tresholds(
        &self,
        exercises_attempted: i32,
        exercise_points: f32,
    ) -> bool {
        self.passes_number_of_exercises_attempted_treshold(exercises_attempted)
            && self.passes_number_of_exercise_points_treshold(exercise_points)
    }

    /// Whether the given number is higher than the exercises attempted treshold. Always returns
    /// true if there is no treshold.
    pub fn passes_number_of_exercises_attempted_treshold(&self, exercises_attempted: i32) -> bool {
        self.number_of_exercises_attempted_treshold
            .map(|x| x <= exercises_attempted)
            .unwrap_or(true)
    }

    /// Whether the given points reach the exercise points treshold. Always returns true if there
    /// is no treshold.
    ///
    /// Points are rounded to two decimals first, as the UI shows them, so 9.999 points pass a
    /// treshold of 10 but 9.99 do not.
    pub fn passes_number_of_exercise_points_treshold(&self, exercise_points: f32) -> bool {
        self.number_of_points_treshold
            .map(|x| f32_to_hundredths(exercise_points) >= i64::from(x) * 100)
            .unwrap_or(true)
    }
}

/// How students get a module's completion, with the thresholds the method uses.
#[derive(Debug, PartialEq, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum CompletionPolicy {
    NotDecided,
    /// Completed automatically once the student reaches the thresholds.
    ByRequirements(CompletionRequirements),
    /// Completed when the student reaches the pass mark of an ended exam linked to the course; the
    /// thresholds are the condition for taking the exam.
    ByExam(CompletionRequirements),
    TeacherAdds,
}

impl CompletionPolicy {
    /// The policy without its thresholds, as stored in `completion_method`.
    pub fn method(&self) -> CompletionMethod {
        match self {
            CompletionPolicy::NotDecided => CompletionMethod::NotDecided,
            CompletionPolicy::ByRequirements(_) => CompletionMethod::ByRequirements,
            CompletionPolicy::ByExam(_) => CompletionMethod::ByExam,
            CompletionPolicy::TeacherAdds => CompletionMethod::TeacherAdds,
        }
    }

    /// The thresholds, for the methods that have them.
    pub fn requirements(&self) -> Option<&CompletionRequirements> {
        match self {
            CompletionPolicy::ByRequirements(requirements)
            | CompletionPolicy::ByExam(requirements) => Some(requirements),
            CompletionPolicy::NotDecided | CompletionPolicy::TeacherAdds => None,
        }
    }

    /// Whether the thresholds count over the whole module or in every chapter.
    pub fn requirement_scope(&self) -> RequirementScope {
        if self.requirements().is_some_and(|r| r.per_chapter.is_some()) {
            RequirementScope::PerChapter
        } else {
            RequirementScope::Overall
        }
    }

    fn to_database_fields(&self) -> CompletionColumns {
        let requirements = self.requirements();
        let per_chapter = requirements.and_then(|r| r.per_chapter.as_ref());
        CompletionColumns {
            completion_method: self.method(),
            exercises_attempted_treshold: requirements
                .and_then(|r| r.number_of_exercises_attempted_treshold),
            points_treshold: requirements.and_then(|r| r.number_of_points_treshold),
            requirement_scope: self.requirement_scope(),
            chapter_points_percentage_threshold: per_chapter.and_then(|c| c.points_percentage),
            chapter_exercises_attempted_percentage_threshold: per_chapter
                .and_then(|c| c.exercises_attempted_percentage),
        }
    }
}

/// The `course_modules` columns a [`CompletionPolicy`] is stored in.
struct CompletionColumns {
    completion_method: CompletionMethod,
    exercises_attempted_treshold: Option<i32>,
    points_treshold: Option<i32>,
    requirement_scope: RequirementScope,
    chapter_points_percentage_threshold: Option<i32>,
    chapter_exercises_attempted_percentage_threshold: Option<i32>,
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    new_course_module: &NewCourseModule,
) -> ModelResult<CourseModule> {
    let completion = new_course_module.completion_policy.to_database_fields();
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
INSERT INTO course_modules (
    id,
    course_id,
    name,
    order_number,
    completion_method,
    automatic_completion_number_of_exercises_attempted_treshold,
    automatic_completion_number_of_points_treshold,
    exam_requirement,
    exam_location_description,
    ects_credits,
    uh_course_code,
    completion_registration_link_override,
    credit_registration_route,
    ending_questions_required,
    chapter_unlock_points_percentage,
    requirement_scope,
    chapter_points_percentage_threshold,
    chapter_exercises_attempted_percentage_threshold
  )
VALUES (
    $1,
    $2,
    $3,
    $4,
    $5,
    $6,
    $7,
    $8,
    $9,
    $10,
    $11,
    $12,
    $13,
    $14,
    $15,
    $16,
    $17,
    $18
  )
RETURNING id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
        ",
        pkey_policy.into_uuid(),
        new_course_module.course_id,
        new_course_module.name,
        new_course_module.order_number,
        completion.completion_method,
        completion.exercises_attempted_treshold,
        completion.points_treshold,
        new_course_module.exam_requirement,
        new_course_module.exam_location_description,
        new_course_module.ects_credits,
        normalize_uh_course_code(new_course_module.uh_course_code.clone()),
        new_course_module.completion_registration_link_override,
        new_course_module.credit_registration_route,
        new_course_module.ending_questions_required,
        new_course_module.chapter_unlock_points_percentage,
        completion.requirement_scope,
        completion.chapter_points_percentage_threshold,
        completion.chapter_exercises_attempted_percentage_threshold,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

pub async fn rename(conn: &mut PgConnection, id: Uuid, name: &str) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE course_modules
SET name = $1
WHERE id = $2
",
        name,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes the module without recording history. Errors with `InvalidRequest` if chapters still
/// belong to it.
pub(crate) async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    let associated_chapters = chapters::get_for_module(conn, id).await?;
    if !associated_chapters.is_empty() {
        return Err(ModelError::new(
            ModelErrorType::InvalidRequest,
            format!(
                "Cannot remove module {id} because it has {} chapters associated with it",
                associated_chapters.len()
            ),
            None,
        ));
    }
    sqlx::query!(
        "
UPDATE course_modules
SET deleted_at = now()
WHERE id = $1
AND deleted_at IS NULL
",
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_all_modules(conn: &mut PgConnection) -> ModelResult<Vec<CourseModule>> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE deleted_at IS NULL
        ",
    )
    .map(|x| x.into())
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<CourseModule> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

pub async fn get_by_ids(conn: &mut PgConnection, ids: &[Uuid]) -> ModelResult<Vec<CourseModule>> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE id = ANY($1)
  AND deleted_at IS NULL
        ",
        ids,
    )
    .map(|x| x.into())
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseModule>> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE course_id = $1
AND deleted_at IS NULL
",
        course_id
    )
    .map(|x| x.into())
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Batched [`get_by_course_id`]: modules for many courses in one query, to group in memory instead
/// of one query per course.
pub async fn get_by_course_ids(
    conn: &mut PgConnection,
    course_ids: &[Uuid],
) -> ModelResult<Vec<CourseModule>> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE course_id = ANY($1)
AND deleted_at IS NULL
",
        course_ids
    )
    .map(|x| x.into())
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_course_id_only_with_open_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseModule>> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT cm.id,
  cm.created_at,
  cm.updated_at,
  cm.deleted_at,
  cm.name,
  cm.course_id,
  cm.order_number,
  cm.copied_from,
  cm.uh_course_code,
  cm.completion_method,
  cm.automatic_completion_number_of_exercises_attempted_treshold,
  cm.automatic_completion_number_of_points_treshold,
  cm.exam_requirement,
  cm.exam_location_description,
  cm.completion_registration_link_override,
  cm.ects_credits,
  cm.certification_enabled,
  cm.credit_registration_route,
  cm.ending_questions_required,
  cm.chapter_unlock_points_percentage,
  cm.requirement_scope,
  cm.chapter_points_percentage_threshold,
  cm.chapter_exercises_attempted_percentage_threshold
FROM course_modules as cm
WHERE EXISTS (
  SELECT 1
  FROM chapters as ch
  WHERE ch.course_module_id = cm.id
    AND ((ch.opens_at < now()) OR ch.opens_at IS NULL)
    AND ch.deleted_at IS NULL
)
  AND cm.course_id = $1
  AND cm.deleted_at IS NULL
",
        course_id
    )
    .map(|x| x.into())
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Gets course module where the given exercise belongs to. This will result in an error in the case
/// of an exam exercise.
pub async fn get_by_exercise_id(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<CourseModule> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        r#"
SELECT course_modules.id AS "id!",
  course_modules.created_at AS "created_at!",
  course_modules.updated_at AS "updated_at!",
  course_modules.deleted_at,
  course_modules.name,
  course_modules.course_id AS "course_id!",
  course_modules.order_number AS "order_number!",
  course_modules.copied_from,
  course_modules.uh_course_code,
  course_modules.completion_method AS "completion_method!",
  course_modules.automatic_completion_number_of_exercises_attempted_treshold,
  course_modules.automatic_completion_number_of_points_treshold,
  course_modules.exam_requirement AS "exam_requirement!",
  course_modules.exam_location_description,
  course_modules.completion_registration_link_override,
  course_modules.ects_credits,
  course_modules.certification_enabled AS "certification_enabled!",
  course_modules.credit_registration_route AS "credit_registration_route!",
  course_modules.ending_questions_required AS "ending_questions_required!",
  course_modules.chapter_unlock_points_percentage,
  course_modules.requirement_scope AS "requirement_scope!",
  course_modules.chapter_points_percentage_threshold,
  course_modules.chapter_exercises_attempted_percentage_threshold
FROM exercises
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
  LEFT JOIN course_modules ON (chapters.course_module_id = course_modules.id)
WHERE exercises.id = $1
  AND chapters.deleted_at IS NULL
  AND course_modules.deleted_at IS NULL
        "#,
        exercise_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

pub async fn get_course_module_id_by_chapter(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> ModelResult<Uuid> {
    let res: Uuid = sqlx::query!(
        r#"
SELECT c.course_module_id
from chapters c
where c.id = $1
  AND deleted_at IS NULL
  "#,
        chapter_id
    )
    .map(|record| record.course_module_id)
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_chapter_and_exercise_counts(
    conn: &mut PgConnection,
    course_module_id: Uuid,
) -> ModelResult<ModuleSizeCounts> {
    let res = sqlx::query_as!(
        ModuleSizeCounts,
        r#"
SELECT COUNT(DISTINCT c.id) AS "chapters!",
  COUNT(e.id) AS "exercises!"
FROM chapters c
  LEFT JOIN exercises e ON e.chapter_id = c.id
  AND e.deleted_at IS NULL
WHERE c.course_module_id = $1
  AND c.deleted_at IS NULL
        "#,
        course_module_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_default_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<CourseModule> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
SELECT id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE course_id = $1
  AND name IS NULL
  AND deleted_at IS NULL
        ",
        course_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

/// Gets all course modules with a matching `uh_course_code` or course `slug`.
///
/// In the latter case only one record at most is returned, but there is no way to distinguish between
/// these two scenarios in advance.
pub async fn get_ids_by_course_slug_or_uh_course_code(
    conn: &mut PgConnection,
    course_slug_or_code: &str,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query!(
        r#"
SELECT course_modules.id AS "id!"
FROM course_modules
  LEFT JOIN courses ON (course_modules.course_id = courses.id)
WHERE (
    course_modules.uh_course_code = $1
    OR courses.slug = $1
  )
  AND course_modules.deleted_at IS NULL
        "#,
        course_slug_or_code,
    )
    .map(|record| record.id)
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Gets course modules for the given course as a map, indexed by the `id` field.
pub async fn get_by_course_id_as_map(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<HashMap<Uuid, CourseModule>> {
    let res = get_by_course_id(conn, course_id)
        .await?
        .into_iter()
        .map(|course_module| (course_module.id, course_module))
        .collect();
    Ok(res)
}

pub async fn get_all_uh_course_codes(conn: &mut PgConnection) -> ModelResult<Vec<String>> {
    let res = sqlx::query!(
        "
SELECT DISTINCT uh_course_code
FROM course_modules
WHERE uh_course_code IS NOT NULL
  AND deleted_at IS NULL
"
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .filter_map(|x| x.uh_course_code)
    .collect();
    Ok(res)
}

/// Shared by the two getters below, so the join lives in one place.
async fn credit_registration_configs(
    conn: &mut PgConnection,
    course_module_id: Option<Uuid>,
    course_id: Option<Uuid>,
) -> ModelResult<Vec<CourseModuleCreditRegistrationConfig>> {
    let res = sqlx::query_as!(
        CourseModuleCreditRegistrationConfig,
        r#"
SELECT cm.id AS course_module_id,
  cm.course_id,
  cm.uh_course_code,
  cm.ects_credits,
  c.paused_at AS "credit_registration_paused_at?",
  c.paused_by_user_id AS "credit_registration_paused_by_user_id?",
  c.pause_reason AS "credit_registration_pause_reason?",
  c.config_checked_at AS "credit_registration_config_checked_at?",
  c.course_code_allowed AS "credit_registration_course_code_allowed?",
  c.config_check_message AS "credit_registration_config_check_message?",
  COALESCE(TRIM(cm.completion_registration_link_override) <> '', FALSE) AS "credit_registration_has_enrolment_link!",
  cm.credit_registration_route
FROM course_modules cm
  LEFT JOIN course_module_suotar_configurations c ON c.course_module_id = cm.id
  AND c.deleted_at IS NULL
WHERE ($1::uuid IS NULL OR cm.id = $1)
  AND ($2::uuid IS NULL OR cm.course_id = $2)
  AND cm.deleted_at IS NULL
ORDER BY cm.course_id,
  cm.order_number
        "#,
        course_module_id,
        course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_credit_registration_config(
    conn: &mut PgConnection,
    course_module_id: Uuid,
) -> ModelResult<CourseModuleCreditRegistrationConfig> {
    credit_registration_configs(conn, Some(course_module_id), None)
        .await?
        .into_iter()
        .next()
        .ok_or_else(missing_model_error(
            ModelErrorType::RecordNotFound,
            "Course module not found".to_string(),
        ))
}

/// Every module of one course with its Suotar configuration, configured or not.
pub async fn get_credit_registration_configs_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseModuleCreditRegistrationConfig>> {
    credit_registration_configs(conn, None, Some(course_id)).await
}

/// One module's completion and credit settings with its Suotar state and whether anyone has
/// completed it, for the course's completion overview.
pub struct CourseModuleCompletionSetup {
    pub id: Uuid,
    pub name: Option<String>,
    pub order_number: i32,
    pub completion_method: CompletionMethod,
    /// Set only for whole-module requirements of the by-requirements and by-exam methods.
    pub automatic_completion_number_of_points_treshold: Option<i32>,
    pub automatic_completion_number_of_exercises_attempted_treshold: Option<i32>,
    pub requirement_scope: RequirementScope,
    /// Set only for per-chapter requirements of the by-requirements and by-exam methods.
    pub chapter_points_percentage_threshold: Option<i32>,
    pub chapter_exercises_attempted_percentage_threshold: Option<i32>,
    pub chapter_unlock_points_percentage: Option<i32>,
    /// Non-deleted chapters of the module with at least one non-deleted exercise.
    pub chapters_with_exercises: i64,
    pub exam_requirement: ExamRequirement,
    pub credit_registration_route: CreditRegistrationRoute,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    pub certification_enabled: bool,
    pub completion_registration_link_override: Option<String>,
    pub has_completions: bool,
    pub credit_registration_course_code_allowed: Option<bool>,
    pub credit_registration_paused_at: Option<DateTime<Utc>>,
    pub credit_registration_pause_reason: Option<String>,
}

impl CourseModuleCompletionSetup {
    /// The per-chapter requirements, when the module counts requirements per chapter and its method
    /// has thresholds.
    pub fn per_chapter(&self) -> Option<ChapterRequirements> {
        matches!(
            self.completion_method,
            CompletionMethod::ByRequirements | CompletionMethod::ByExam
        )
        .then(|| {
            ChapterRequirements::from_columns(
                self.requirement_scope,
                self.chapter_points_percentage_threshold,
                self.chapter_exercises_attempted_percentage_threshold,
            )
        })
        .flatten()
    }
}

/// The course's modules in order, each with what [`CourseModuleCompletionSetup`] carries.
pub async fn get_completion_setups_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseModuleCompletionSetup>> {
    let res = sqlx::query_as!(
        CourseModuleCompletionSetup,
        r#"
SELECT cm.id,
  cm.name,
  cm.order_number,
  cm.completion_method,
  cm.automatic_completion_number_of_points_treshold,
  cm.automatic_completion_number_of_exercises_attempted_treshold,
  cm.requirement_scope AS "requirement_scope!",
  cm.chapter_points_percentage_threshold,
  cm.chapter_exercises_attempted_percentage_threshold,
  cm.chapter_unlock_points_percentage,
  (
    SELECT COUNT(*)
    FROM chapters ch
    WHERE ch.course_module_id = cm.id
      AND ch.deleted_at IS NULL
      AND EXISTS (
        SELECT 1
        FROM exercises e
        WHERE e.chapter_id = ch.id
          AND e.deleted_at IS NULL
      )
  ) AS "chapters_with_exercises!",
  cm.exam_requirement,
  cm.credit_registration_route,
  cm.uh_course_code,
  cm.ects_credits,
  cm.certification_enabled,
  cm.completion_registration_link_override,
  EXISTS (
    SELECT 1
    FROM course_module_completions cmc
    WHERE cmc.course_module_id = cm.id
      AND cmc.course_id = cm.course_id
      AND cmc.deleted_at IS NULL
  ) AS "has_completions!",
  c.course_code_allowed AS "credit_registration_course_code_allowed?",
  c.paused_at AS "credit_registration_paused_at?",
  c.pause_reason AS "credit_registration_pause_reason?"
FROM course_modules cm
  LEFT JOIN course_module_suotar_configurations c ON c.course_module_id = cm.id
  AND c.deleted_at IS NULL
WHERE cm.course_id = $1
  AND cm.deleted_at IS NULL
ORDER BY cm.order_number
        "#,
        course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Sets how students pass the module, without recording history. `exam_requirement` must fit
/// the policy (see the `course_module_completion_method_fits_exam` constraint).
pub async fn update_completion_policy(
    conn: &mut PgConnection,
    id: Uuid,
    completion_policy: &CompletionPolicy,
    exam_requirement: ExamRequirement,
) -> ModelResult<CourseModule> {
    let completion = completion_policy.to_database_fields();
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
UPDATE course_modules
SET completion_method = $1,
  automatic_completion_number_of_exercises_attempted_treshold = $2,
  automatic_completion_number_of_points_treshold = $3,
  exam_requirement = $4,
  requirement_scope = $5,
  chapter_points_percentage_threshold = $6,
  chapter_exercises_attempted_percentage_threshold = $7
WHERE id = $8
  AND deleted_at IS NULL
RETURNING id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
        ",
        completion.completion_method,
        completion.exercises_attempted_treshold,
        completion.points_treshold,
        exam_requirement,
        completion.requirement_scope,
        completion.chapter_points_percentage_threshold,
        completion.chapter_exercises_attempted_percentage_threshold,
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

pub async fn update_uh_course_code(
    conn: &mut PgConnection,
    id: Uuid,
    uh_course_code: Option<String>,
) -> ModelResult<CourseModule> {
    let res = sqlx::query_as!(
        CourseModulesSchema,
        "
UPDATE course_modules
SET uh_course_code = $1
WHERE id = $2
  AND deleted_at IS NULL
RETURNING id,
  created_at,
  updated_at,
  deleted_at,
  name,
  course_id,
  order_number,
  copied_from,
  uh_course_code,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  completion_registration_link_override,
  ects_credits,
  certification_enabled,
  credit_registration_route,
  ending_questions_required,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
        ",
        normalize_uh_course_code(uh_course_code),
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.into())
}

/// Sets the UH course codes, ECTS credits and registration link overrides of the course's modules
/// as the course auditing view edits them, leaving their other fields alone. Modules of other
/// courses are ignored. Returns the ids of the updated modules.
pub async fn update_auditing_fields(
    conn: &mut PgConnection,
    course_id: Uuid,
    modules: Vec<CourseAuditingModuleUpdate>,
) -> ModelResult<Vec<Uuid>> {
    for module in &modules {
        validate_completion_registration_link(
            module.completion_registration_link_override.as_deref(),
        )?;
    }
    let (ids, uh_course_codes, completion_registration_link_overrides, ects_credits): (
        Vec<_>,
        Vec<_>,
        Vec<_>,
        Vec<_>,
    ) = multiunzip(modules.into_iter().map(|m| {
        (
            m.id,
            normalize_uh_course_code(m.uh_course_code),
            m.completion_registration_link_override,
            m.ects_credits,
        )
    }));
    let updated_ids = sqlx::query_scalar!(
        r#"
UPDATE course_modules cm
SET uh_course_code = v.uh_course_code,
  completion_registration_link_override = v.completion_registration_link_override,
  ects_credits = v.ects_credits
FROM (
    SELECT *
    FROM UNNEST(
        $1::uuid [],
        $2::TEXT [],
        $3::TEXT [],
        $4::FLOAT8 []
      ) AS v(
        id,
        uh_course_code,
        completion_registration_link_override,
        ects_credits
      )
  ) AS v
WHERE cm.id = v.id
  AND cm.course_id = $5
  AND cm.deleted_at IS NULL
RETURNING cm.id
"#,
        &ids,
        &uh_course_codes as &[Option<String>],
        &completion_registration_link_overrides as &[Option<String>],
        &ects_credits as &[Option<f32>],
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(updated_ids)
}

/// Errors with `InvalidRequest` unless `link` is empty or an absolute `https://` URL. Students get
/// the link as an `href`, so no other scheme may be stored.
pub fn validate_completion_registration_link(link: Option<&str>) -> ModelResult<()> {
    let Some(link) = link.map(str::trim).filter(|link| !link.is_empty()) else {
        return Ok(());
    };
    match Url::parse(link) {
        Ok(url) if url.scheme() == "https" && url.host().is_some() => Ok(()),
        _ => Err(model_err!(
            InvalidRequest,
            "The completion registration link must be an absolute https:// URL.".to_string()
        )),
    }
}

/// Errors with `InvalidRequest` naming the first rule a module's completion and credit settings
/// break: the exam, completion method and credit registration route must fit together, per-chapter
/// requirements need a percentage of 1–100 and no module-wide thresholds, an exam
/// elsewhere needs a description, the course code and credits are always required, and the
/// registration link is required when this platform registers the credits.
///
/// Teacher-facing edits only; seeding and copying write whatever they are given.
pub fn validate_completion_settings(module: &ModuleSnapshot) -> ModelResult<()> {
    let name = module.name.as_deref().unwrap_or("the default module");
    let invalid = |message: &str| Err(model_err!(InvalidRequest, format!("{name}: {message}")));
    let exam = module.exam_requirement;
    match (&module.completion_policy, exam) {
        (CompletionPolicy::ByExam(_), ExamRequirement::None) => {
            return invalid("students can't pass by the exam when no exam is required.");
        }
        (CompletionPolicy::ByExam(_), _) if exam.is_outside_platform() => {
            return invalid(
                "students can't pass by an exam held outside this platform; the teacher adds the completions.",
            );
        }
        (CompletionPolicy::ByRequirements(_), ExamRequirement::None) => {}
        (CompletionPolicy::ByRequirements(_), _) => {
            return invalid("students can't pass by requirements alone when an exam is required.");
        }
        _ => {}
    }
    if let Some(requirements) = module.completion_policy.requirements() {
        let thresholds = [
            requirements.number_of_exercises_attempted_treshold,
            requirements.number_of_points_treshold,
        ];
        if thresholds.iter().flatten().any(|threshold| *threshold < 0) {
            return invalid("requirements can't be negative.");
        }
        if let Some(per_chapter) = &requirements.per_chapter {
            if thresholds.iter().any(Option::is_some) {
                return invalid(
                    "requirements per chapter can't be combined with requirements for the whole module.",
                );
            }
            let percentages = [
                per_chapter.points_percentage,
                per_chapter.exercises_attempted_percentage,
            ];
            if percentages.iter().all(Option::is_none) {
                return invalid(
                    "requirements per chapter need a percentage of points or of exercises attempted.",
                );
            }
            for percentage in percentages.into_iter().flatten() {
                check_percentage(
                    &format!("{name}: percentages per chapter"),
                    percentage,
                    &MODULE_CHAPTER_PERCENTAGE_RANGE,
                )?;
            }
        }
        if matches!(
            module.completion_policy,
            CompletionPolicy::ByRequirements(_)
        ) && !requirements.has_any_threshold()
        {
            return invalid("passing by requirements needs at least one requirement.");
        }
    }
    if exam == ExamRequirement::Elsewhere
        && !is_non_blank(module.exam_location_description.as_deref())
    {
        return invalid("describe where the exam is held.");
    }
    if module.credit_registration_route == CreditRegistrationRoute::External
        && !exam.is_outside_platform()
    {
        return invalid(
            "credits can be registered outside this platform only when the exam is held outside it.",
        );
    }
    if module.credit_registration_route == CreditRegistrationRoute::CertificateOnly
        && exam.is_outside_platform()
    {
        return invalid(
            "a module with an exam outside this platform can't be certificate only; either this platform or the teacher registers its credits.",
        );
    }
    if !is_non_blank(module.uh_course_code.as_deref()) {
        return invalid("the course code is required.");
    }
    if module.ects_credits.is_none_or(|credits| credits <= 0.0) {
        return invalid("the credits are required.");
    }
    if module.credit_registration_route == CreditRegistrationRoute::Platform
        && !is_non_blank(module.completion_registration_link_override.as_deref())
    {
        return invalid(
            "the registration link is required when this platform registers the credits.",
        );
    }
    Ok(())
}

/// Holds an edit of a module to the editor's rules when it touches the completion or credit settings
/// (see [`validate_completion_settings`]). `previous` is `None` for a new module. Reordering or
/// renaming alone must not force filling in settings the module has lacked so far.
pub fn validate_completion_settings_if_changed(
    previous: Option<&ModuleSnapshot>,
    next: &ModuleSnapshot,
) -> ModelResult<()> {
    if previous.is_some_and(|previous| previous.completion_settings() == next.completion_settings())
    {
        return Ok(());
    }
    validate_completion_registration_link(next.completion_registration_link_override.as_deref())?;
    validate_completion_settings(next)
}

/// Errors with `InvalidRequest` unless every module and chapter id is a live row of `course_id`.
async fn ensure_belong_to_course(
    conn: &mut PgConnection,
    course_id: Uuid,
    module_ids: &[Uuid],
    chapter_ids: &[Uuid],
) -> ModelResult<()> {
    let res = sqlx::query!(
        r#"
SELECT NOT EXISTS (
    SELECT 1
    FROM UNNEST($2::uuid []) AS ids(id)
    WHERE NOT EXISTS (
        SELECT 1
        FROM course_modules cm
        WHERE cm.id = ids.id
          AND cm.course_id = $1
          AND cm.deleted_at IS NULL
      )
  )
  AND NOT EXISTS (
    SELECT 1
    FROM UNNEST($3::uuid []) AS ids(id)
    WHERE NOT EXISTS (
        SELECT 1
        FROM chapters c
        WHERE c.id = ids.id
          AND c.course_id = $1
          AND c.deleted_at IS NULL
      )
  ) AS "all_belong!"
"#,
        course_id,
        module_ids,
        chapter_ids,
    )
    .fetch_one(conn)
    .await?;
    if !res.all_belong {
        return Err(model_err!(
            InvalidRequest,
            "Every module and chapter in the update must belong to the course.".to_string()
        ));
    }
    Ok(())
}

/// Applies the module editor's changes to `course_id` in one transaction, through
/// [`upsert_from_snapshot`], and records the modules and chapters it changed in their history.
///
/// Rejects the whole update if any referenced module or chapter is not in the course, if a module
/// fails [`upsert_from_snapshot`]'s checks, or if the update leaves points requirements for opening
/// chapters that students could not meet (see
/// [`chapter_unlocking::with_unlock_settings_change`]). `actor_user_id` is the author of the
/// history rows and of the registrations [`upsert_from_snapshot`] cancels.
pub async fn update_modules(
    conn: &mut PgConnection,
    course_id: Uuid,
    updates: ModuleUpdates,
    actor_user_id: Uuid,
) -> ModelResult<()> {
    let mut tx = conn.begin().await?;
    crate::courses::defer_structure_constraints(&mut tx).await?;

    let module_ids: Vec<Uuid> = updates
        .modified_modules
        .iter()
        .map(|m| m.id)
        .chain(updates.deleted_modules.iter().copied())
        .chain(updates.moved_chapters.iter().map(|(_, module)| *module))
        .collect();
    let chapter_ids: Vec<Uuid> = updates
        .new_modules
        .iter()
        .flat_map(|m| m.chapters.iter().copied())
        .chain(updates.moved_chapters.iter().map(|(chapter, _)| *chapter))
        .collect();
    ensure_belong_to_course(&mut tx, course_id, &module_ids, &chapter_ids).await?;
    chapter_unlocking::with_unlock_settings_change(
        &mut tx,
        course_id,
        async move |tx: &mut PgConnection| {
            write_module_updates(tx, course_id, updates, chapter_ids, actor_user_id).await
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The writes of [`update_modules`], after its checks.
async fn write_module_updates(
    conn: &mut PgConnection,
    course_id: Uuid,
    updates: ModuleUpdates,
    chapter_ids: Vec<Uuid>,
    actor_user_id: Uuid,
) -> ModelResult<()> {
    let author = HistoryAuthor::user(actor_user_id);

    let mut written_module_ids = Vec::new();
    for module in updates.modified_modules {
        // destructure so new fields cause a compilation error here
        let ModifiedModule {
            id,
            name,
            order_number,
            uh_course_code,
            ects_credits,
            completion_policy,
            exam_requirement,
            exam_location_description,
            completion_registration_link_override,
            credit_registration_route,
            chapter_unlock_points_percentage,
        } = module;
        let current = ModuleSnapshot::from(get_by_id(conn, id).await?);
        let snapshot = ModuleSnapshot {
            name: name.or(current.name.clone()),
            order_number,
            completion_policy,
            exam_requirement,
            exam_location_description,
            uh_course_code,
            ects_credits,
            completion_registration_link_override,
            credit_registration_route,
            chapter_unlock_points_percentage,
            ..current.clone()
        };
        validate_completion_settings_if_changed(Some(&current), &snapshot)?;
        upsert_from_snapshot(conn, &snapshot, actor_user_id).await?;
        written_module_ids.push(id);
    }
    for new in updates.new_modules {
        // destructure so new fields cause a compilation error here
        let NewModule {
            name,
            order_number,
            chapters,
            uh_course_code,
            ects_credits,
            completion_policy,
            exam_requirement,
            exam_location_description,
            completion_registration_link_override,
            credit_registration_route,
            chapter_unlock_points_percentage,
        } = new;
        let snapshot = NewCourseModule::new(course_id, Some(name), order_number)
            .set_completion_policy(completion_policy)
            .set_exam_requirement(exam_requirement, exam_location_description)
            .set_uh_course_code(uh_course_code)
            .set_ects_credits(ects_credits)
            .set_completion_registration_link_override(completion_registration_link_override)
            .set_credit_registration_route(credit_registration_route)
            .set_chapter_unlock_points_percentage(chapter_unlock_points_percentage)
            .into_snapshot(Uuid::new_v4());
        validate_completion_settings_if_changed(None, &snapshot)?;
        upsert_from_snapshot(conn, &snapshot, actor_user_id).await?;
        for chapter in chapters {
            chapters::set_module(conn, chapter, snapshot.id).await?;
        }
        written_module_ids.push(snapshot.id);
    }
    for (chapter, module) in &updates.moved_chapters {
        chapters::set_module(conn, *chapter, *module).await?;
    }
    for deleted in updates.deleted_modules {
        entity_history::record_deleted(conn, ContentEntityType::Module, deleted, author).await?;
        delete(conn, deleted).await?;
    }

    let changed: Vec<_> = written_module_ids
        .into_iter()
        .map(|id| EntityKey::new(ContentEntityType::Module, id))
        .chain(
            chapter_ids
                .into_iter()
                .map(|id| EntityKey::new(ContentEntityType::Chapter, id)),
        )
        .collect();
    entity_history::record_current_many(conn, &changed, author).await?;
    Ok(())
}

/// Turns certificate generation on or off and records the result in the module's history.
pub async fn update_certification_enabled(
    conn: &mut PgConnection,
    id: Uuid,
    enabled: bool,
    author_user_id: Uuid,
) -> ModelResult<()> {
    entity_history::save_recording(
        conn,
        ContentEntityType::Module,
        id,
        HistoryAuthor::user(author_user_id),
        async |tx| {
            let module = ModuleSnapshot {
                certification_enabled: enabled,
                ..ModuleSnapshot::from(get_by_id(&mut *tx, id).await?)
            };
            upsert_from_snapshot(tx, &module, author_user_id).await
        },
    )
    .await
}

/// Writes every field of the snapshot to the module, creating it with the snapshot's id if it does
/// not exist and bringing it back if it is deleted. Does not record history.
///
/// Errors with `InvalidRequest` if the completion registration link fails
/// [`validate_completion_registration_link`], or if `chapter_unlock_points_percentage` is outside
/// [`MODULE_CHAPTER_PERCENTAGE_RANGE`]. Moving the module off the
/// [`CreditRegistrationRoute::Platform`] route cancels its registrations not yet sent, on behalf
/// of `actor_user_id`.
pub async fn upsert_from_snapshot(
    conn: &mut PgConnection,
    snapshot: &ModuleSnapshot,
    actor_user_id: Uuid,
) -> ModelResult<()> {
    validate_completion_registration_link(
        snapshot.completion_registration_link_override.as_deref(),
    )?;
    if let Some(percentage) = snapshot.chapter_unlock_points_percentage {
        check_percentage(
            "The share of a chapter's points that opens the next chapter",
            percentage,
            &MODULE_CHAPTER_PERCENTAGE_RANGE,
        )?;
    }
    let previous_route = get_by_id(conn, snapshot.id)
        .await
        .optional()?
        .map(|module| module.credit_registration_route);
    let completion = snapshot.completion_policy.to_database_fields();
    sqlx::query!(
        "
INSERT INTO course_modules (
    id,
    course_id,
    name,
    order_number,
    completion_method,
    automatic_completion_number_of_exercises_attempted_treshold,
    automatic_completion_number_of_points_treshold,
    exam_requirement,
    exam_location_description,
    certification_enabled,
    uh_course_code,
    ects_credits,
    completion_registration_link_override,
    credit_registration_route,
    chapter_unlock_points_percentage,
    requirement_scope,
    chapter_points_percentage_threshold,
    chapter_exercises_attempted_percentage_threshold
  )
VALUES (
    $1,
    $2,
    $3,
    $4,
    $5,
    $6,
    $7,
    $8,
    $9,
    $10,
    $11,
    $12,
    $13,
    $14,
    $15,
    $16,
    $17,
    $18
  ) ON CONFLICT (id) DO
UPDATE
SET name = EXCLUDED.name,
  order_number = EXCLUDED.order_number,
  completion_method = EXCLUDED.completion_method,
  automatic_completion_number_of_exercises_attempted_treshold = EXCLUDED.automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold = EXCLUDED.automatic_completion_number_of_points_treshold,
  exam_requirement = EXCLUDED.exam_requirement,
  exam_location_description = EXCLUDED.exam_location_description,
  certification_enabled = EXCLUDED.certification_enabled,
  uh_course_code = EXCLUDED.uh_course_code,
  ects_credits = EXCLUDED.ects_credits,
  completion_registration_link_override = EXCLUDED.completion_registration_link_override,
  credit_registration_route = EXCLUDED.credit_registration_route,
  chapter_unlock_points_percentage = EXCLUDED.chapter_unlock_points_percentage,
  requirement_scope = EXCLUDED.requirement_scope,
  chapter_points_percentage_threshold = EXCLUDED.chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold = EXCLUDED.chapter_exercises_attempted_percentage_threshold,
  deleted_at = NULL
WHERE course_modules.course_id = EXCLUDED.course_id
        ",
        snapshot.id,
        snapshot.course_id,
        snapshot.name,
        snapshot.order_number,
        completion.completion_method,
        completion.exercises_attempted_treshold,
        completion.points_treshold,
        snapshot.exam_requirement,
        snapshot.exam_location_description,
        snapshot.certification_enabled,
        normalize_uh_course_code(snapshot.uh_course_code.clone()),
        snapshot.ects_credits,
        snapshot.completion_registration_link_override,
        snapshot.credit_registration_route,
        snapshot.chapter_unlock_points_percentage,
        completion.requirement_scope,
        completion.chapter_points_percentage_threshold,
        completion.chapter_exercises_attempted_percentage_threshold,
    )
    .execute(&mut *conn)
    .await?;
    if previous_route == Some(CreditRegistrationRoute::Platform)
        && snapshot.credit_registration_route != CreditRegistrationRoute::Platform
    {
        crate::credit_registrations::cancel_unsent_for_course_module(
            conn,
            snapshot.id,
            actor_user_id,
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    mod completion_requirements {
        use uuid::Uuid;

        use super::super::CompletionRequirements;

        #[test]
        fn passes_exercise_tresholds() {
            let requirements1 = CompletionRequirements {
                course_module_id: Uuid::parse_str("66d98fc6-784a-4b39-a494-24ae9b1c9b14").unwrap(),
                number_of_exercises_attempted_treshold: Some(10),
                number_of_points_treshold: Some(50),
                per_chapter: None,
            };
            let requirements2 = CompletionRequirements {
                course_module_id: Uuid::parse_str("66d98fc6-784a-4b39-a494-24ae9b1c9b14").unwrap(),
                number_of_exercises_attempted_treshold: Some(50),
                number_of_points_treshold: Some(10),
                per_chapter: None,
            };

            let requirements3 = CompletionRequirements {
                course_module_id: Uuid::parse_str("66d98fc6-784a-4b39-a494-24ae9b1c9b14").unwrap(),
                number_of_exercises_attempted_treshold: Some(0),
                number_of_points_treshold: Some(0),
                per_chapter: None,
            };

            let requirements4 = CompletionRequirements {
                course_module_id: Uuid::parse_str("66d98fc6-784a-4b39-a494-24ae9b1c9b14").unwrap(),
                number_of_exercises_attempted_treshold: Some(10),
                number_of_points_treshold: None,
                per_chapter: None,
            };

            let requirements5 = CompletionRequirements {
                course_module_id: Uuid::parse_str("66d98fc6-784a-4b39-a494-24ae9b1c9b14").unwrap(),
                number_of_exercises_attempted_treshold: None,
                number_of_points_treshold: Some(10),
                per_chapter: None,
            };
            assert!(requirements1.passes_exercise_tresholds(10, 50.0));
            assert!(requirements2.passes_exercise_tresholds(50, 10.0));

            assert!(!requirements1.passes_exercise_tresholds(50, 10.0));
            assert!(!requirements2.passes_exercise_tresholds(10, 50.0));

            assert!(!requirements1.passes_exercise_tresholds(100, 0.0));
            assert!(!requirements2.passes_exercise_tresholds(100, 0.0));

            assert!(requirements3.passes_exercise_tresholds(1, 1.0));
            assert!(requirements3.passes_exercise_tresholds(0, 0.0));

            assert!(requirements4.passes_exercise_tresholds(10, 1.0));
            assert!(!requirements4.passes_exercise_tresholds(1, 10.0));

            assert!(requirements5.passes_exercise_tresholds(0, 10.0));
            assert!(!requirements5.passes_exercise_tresholds(10, 0.0));
            assert!(requirements5.passes_exercise_tresholds(0, 9.999));
            assert!(!requirements5.passes_exercise_tresholds(0, 9.99));
        }
    }

    mod per_chapter_validation {
        use uuid::Uuid;

        use super::super::*;

        fn module(
            per_chapter: ChapterRequirements,
            points_treshold: Option<i32>,
        ) -> ModuleSnapshot {
            let mut module = ModuleSnapshot::new(Uuid::new_v4(), Uuid::new_v4());
            module.completion_policy = CompletionPolicy::ByRequirements(CompletionRequirements {
                course_module_id: module.id,
                number_of_exercises_attempted_treshold: None,
                number_of_points_treshold: points_treshold,
                per_chapter: Some(per_chapter),
            });
            module.exam_requirement = ExamRequirement::None;
            module.uh_course_code = Some("TKT00000".to_string());
            module.ects_credits = Some(5.0);
            module.completion_registration_link_override =
                Some("https://example.com/register".to_string());
            module.credit_registration_route = CreditRegistrationRoute::Platform;
            module
        }

        fn percentages(points: Option<i32>, attempted: Option<i32>) -> ChapterRequirements {
            ChapterRequirements {
                points_percentage: points,
                exercises_attempted_percentage: attempted,
            }
        }

        #[test]
        fn accepts_percentages_within_range() {
            assert!(
                validate_completion_settings(&module(percentages(Some(1), None), None)).is_ok()
            );
            assert!(
                validate_completion_settings(&module(percentages(None, Some(100)), None)).is_ok()
            );
        }

        #[test]
        fn rejects_missing_or_out_of_range_percentages() {
            assert!(validate_completion_settings(&module(percentages(None, None), None)).is_err());
            assert!(
                validate_completion_settings(&module(percentages(Some(0), None), None)).is_err()
            );
            assert!(
                validate_completion_settings(&module(percentages(Some(50), Some(101)), None))
                    .is_err()
            );
        }

        #[test]
        fn rejects_module_wide_thresholds_alongside() {
            assert!(
                validate_completion_settings(&module(percentages(Some(50), None), Some(10)))
                    .is_err()
            );
        }
    }
}
