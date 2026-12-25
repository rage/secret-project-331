use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::ModelResult;
use crate::course_instances;
use crate::course_instances::NewCourseInstance;
use crate::course_language_groups;
use crate::courses::Course;
use crate::courses::NewCourse;
use crate::courses::get_course;
use crate::courses::{ChapterUnlockRule, CourseAiPolicy, ExerciseNumbering};
use crate::exams;
use crate::exams::Exam;
use crate::exams::NewExam;
use crate::lti::lti_tool_resource_links::{LINK_ID_ATTRIBUTE, LTI_TOOL_BLOCK};
use crate::page_history::{self, HistoryChangeReason, PageHistoryContent};
use crate::pages;
use crate::prelude::*;

pub async fn copy_course(
    conn: &mut PgConnection,
    course_id: Uuid,
    new_course: &NewCourse,
    same_language_group: bool,
    user_id: Uuid,
) -> ModelResult<Course> {
    let mut tx = conn.begin().await?;
    let parent_course = get_course(&mut tx, course_id).await?;
    let course_language_group_id = if same_language_group {
        parent_course.course_language_group_id
    } else {
        course_language_groups::insert(&mut tx, PKeyPolicy::Generate, &new_course.slug).await?
    };

    let copied_course = copy_course_with_language_group(
        &mut tx,
        course_id,
        course_language_group_id,
        new_course,
        user_id,
    )
    .await?;

    tx.commit().await?;

    Ok(copied_course)
}

pub async fn copy_course_with_language_group(
    conn: &mut PgConnection,
    src_course_id: Uuid,
    target_clg_id: Uuid,
    new_course: &NewCourse,
    user_id: Uuid,
) -> ModelResult<Course> {
    let parent_course = get_course(conn, src_course_id).await?;
    let same_clg = target_clg_id == parent_course.course_language_group_id;
    let description = if new_course.description.trim().is_empty() {
        parent_course.description.clone()
    } else {
        Some(new_course.description.clone())
    };

    let mut tx = conn.begin().await?;

    let copied_course = sqlx::query_as!(
        Course,
        r#"
INSERT INTO courses (
    name,
    organization_id,
    slug,
    content_search_language,
    language_code,
    copied_from,
    course_language_group_id,
    is_draft,
    base_module_completion_requires_n_submodule_completions,
    can_add_chatbot,
    is_unlisted,
    is_joinable_by_code_only,
    join_code,
    ask_marketing_consent,
    description,
    flagged_answers_threshold,
    flagged_answers_skip_manual_review_and_allow_retry,
    cheater_detection_enabled,
    chapter_locking_enabled,
    ai_policy,
    course_material_ai_instructions,
    is_test_mode,
    chapter_unlock_rule,
    exercise_numbering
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
    $18,
    $19,
    $20,
    $21,
    $22,
    $23,
    $24
  )
RETURNING id,
  name,
  created_at,
  updated_at,
  organization_id,
  deleted_at,
  slug,
  content_search_language::text,
  language_code,
  copied_from,
  course_language_group_id,
  description,
  is_draft,
  is_test_mode,
  base_module_completion_requires_n_submodule_completions,
  can_add_chatbot,
  is_unlisted,
  is_joinable_by_code_only,
  join_code,
  ask_marketing_consent,
  flagged_answers_threshold,
  flagged_answers_skip_manual_review_and_allow_retry,
  closed_at,
  closed_additional_message,
  closed_course_successor_id,
  chapter_locking_enabled,
  cheater_detection_enabled,
  ai_policy,
  course_material_ai_instructions,
  chapter_unlock_rule,
  exercise_numbering
        "#,
        new_course.name,
        new_course.organization_id,
        new_course.slug,
        parent_course.content_search_language as _,
        new_course.language_code,
        parent_course.id,
        target_clg_id,
        new_course.is_draft,
        parent_course.base_module_completion_requires_n_submodule_completions,
        parent_course.can_add_chatbot,
        new_course.is_unlisted,
        new_course.is_joinable_by_code_only,
        new_course.join_code,
        new_course.ask_marketing_consent,
        description,
        parent_course.flagged_answers_threshold,
        parent_course.flagged_answers_skip_manual_review_and_allow_retry,
        parent_course.cheater_detection_enabled,
        parent_course.chapter_locking_enabled,
        parent_course.ai_policy as CourseAiPolicy,
        parent_course.course_material_ai_instructions,
        new_course.is_test_mode,
        parent_course.chapter_unlock_rule as ChapterUnlockRule,
        parent_course.exercise_numbering as ExerciseNumbering,
    )
    .fetch_one(&mut *tx)
    .await?;

    let mut content_rewrite = ContentRewrite::new(copied_course.id);
    content_rewrite.source_course_id = Some(src_course_id);
    content_rewrite.course_slugs = Some((&parent_course.slug, &new_course.slug));

    // Suotar configurations stay behind: `completes_as_partial_attainment` is a credit
    // registration admin's decision per module, not something a course copy may extend.
    content_rewrite.course_module_ids =
        copy_course_modules(&mut tx, copied_course.id, src_course_id).await?;
    copy_course_chapters(&mut tx, copied_course.id, src_course_id).await?;

    if new_course.copy_user_permissions {
        copy_user_permissions(&mut tx, copied_course.id, src_course_id, user_id).await?;
    }

    let page_contents = copy_course_pages_and_return_contents(
        &mut tx,
        copied_course.id,
        src_course_id,
        target_clg_id,
        same_clg,
    )
    .await?;

    set_chapter_front_pages(&mut tx, copied_course.id).await?;

    content_rewrite.exercise_ids = copy_course_exercises(
        &mut tx,
        copied_course.id,
        src_course_id,
        target_clg_id,
        same_clg,
    )
    .await?;

    // The links reference the copied exercises.
    content_rewrite.lti_link_ids =
        copy_lti_tool_resource_links(&mut tx, copied_course.id, src_course_id).await?;

    copy_exercise_slides(&mut tx, copied_course.id, src_course_id).await?;
    copy_exercise_tasks(&mut tx, copied_course.id, src_course_id).await?;

    // We don't copy course instances at the moment because they are not related to the course content, and someone might want to take the content without the instances. We could add an option to copy them in the future.
    let course_instance = course_instances::insert(
        &mut tx,
        PKeyPolicy::Generate,
        NewCourseInstance {
            course_id: copied_course.id,
            name: None,
            description: None,
            support_email: None,
            teacher_in_charge_name: &new_course.teacher_in_charge_name,
            teacher_in_charge_email: &new_course.teacher_in_charge_email,
            opening_time: None,
            closing_time: None,
        },
    )
    .await?;
    content_rewrite.course_instance_id = Some(course_instance.id);

    copy_peer_or_self_review_configs(&mut tx, copied_course.id, src_course_id).await?;
    copy_peer_or_self_review_questions(&mut tx, copied_course.id, src_course_id).await?;
    copy_material_references(&mut tx, copied_course.id, src_course_id).await?;
    copy_glossary_entries(&mut tx, copied_course.id, src_course_id).await?;

    // Copy course configurations and optional content
    copy_certificate_configurations_and_requirements(&mut tx, copied_course.id, src_course_id)
        .await?;
    content_rewrite.chatbot_configuration_ids =
        copy_chatbot_configurations(&mut tx, copied_course.id, src_course_id).await?;
    copy_cheater_thresholds(&mut tx, copied_course.id, src_course_id).await?;
    copy_course_custom_privacy_policy_checkbox_texts(&mut tx, copied_course.id, src_course_id)
        .await?;
    // Not copied: publications to LTI platforms and the course's own LTI tool deployments. A person decides
    // which platforms may open the copy and which tools it may use. Publications belong to the language
    // group, so they cover a copy within it.
    copy_exercise_repositories(&mut tx, copied_course.id, src_course_id).await?;
    copy_partners_blocks(&mut tx, copied_course.id, src_course_id).await?;
    copy_privacy_links(&mut tx, copied_course.id, src_course_id).await?;
    content_rewrite.consent_form_question_ids =
        copy_research_consent_forms_and_questions(&mut tx, copied_course.id, src_course_id).await?;
    copy_email_templates(&mut tx, copied_course.id, src_course_id).await?;
    content_rewrite.code_giveaway_ids =
        copy_code_giveaways(&mut tx, copied_course.id, src_course_id).await?;
    copy_page_audio_files(&mut tx, copied_course.id, src_course_id).await?;

    let copied_page_ids = page_contents.keys().copied().collect::<Vec<_>>();
    rewrite_page_contents(&mut tx, page_contents, &content_rewrite).await?;
    rewrite_course_texts(&mut tx, copied_course.id, &content_rewrite).await?;
    insert_page_history_for_copies(&mut tx, &copied_page_ids, user_id).await?;

    tx.commit().await?;

    Ok(copied_course)
}

pub async fn copy_exam(
    conn: &mut PgConnection,
    parent_exam_id: &Uuid,
    new_exam: &NewExam,
    user_id: Uuid,
) -> ModelResult<Exam> {
    let mut tx = conn.begin().await?;
    let copied_exam = copy_exam_content(&mut tx, parent_exam_id, new_exam, None, user_id).await?;
    tx.commit().await?;
    Ok(copied_exam)
}

async fn copy_exam_content(
    tx: &mut PgConnection,
    parent_exam_id: &Uuid,
    new_exam: &NewExam,
    new_exam_id: Option<Uuid>,
    user_id: Uuid,
) -> ModelResult<Exam> {
    let parent_exam = exams::get(tx, *parent_exam_id).await?;

    let parent_exam_fields = sqlx::query!(
        "
SELECT *
FROM exams
WHERE id = $1
        ",
        parent_exam.id
    )
    .fetch_one(&mut *tx)
    .await?;

    let final_exam_id = new_exam_id.unwrap_or_else(Uuid::new_v4);

    // create new exam
    let copied_exam = sqlx::query!(
        "
INSERT INTO exams(
    id,
    name,
    organization_id,
    instructions,
    starts_at,
    ends_at,
    language,
    time_minutes,
    minimum_points_treshold,
    grade_manually
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
RETURNING *
        ",
        final_exam_id,
        new_exam.name,
        parent_exam_fields.organization_id,
        parent_exam.instructions,
        new_exam.starts_at,
        new_exam.ends_at,
        parent_exam_fields.language,
        new_exam.time_minutes,
        new_exam.minimum_points_treshold,
        new_exam.grade_manually,
    )
    .fetch_one(&mut *tx)
    .await?;

    let page_contents =
        copy_exam_pages_and_return_contents(&mut *tx, copied_exam.id, parent_exam.id).await?;

    let mut content_rewrite = ContentRewrite::new(copied_exam.id);
    content_rewrite.exercise_ids =
        copy_exam_exercises(&mut *tx, copied_exam.id, parent_exam.id).await?;

    copy_exercise_slides(&mut *tx, copied_exam.id, parent_exam.id).await?;
    copy_exercise_tasks(&mut *tx, copied_exam.id, parent_exam.id).await?;
    copy_exercise_repositories(&mut *tx, copied_exam.id, parent_exam.id).await?;
    copy_page_audio_files(&mut *tx, copied_exam.id, parent_exam.id).await?;
    // Publications to LTI platforms are not copied: a person decides which platforms may open the copy.

    let copied_page_ids = page_contents.keys().copied().collect::<Vec<_>>();
    rewrite_page_contents(&mut *tx, page_contents, &content_rewrite).await?;
    insert_page_history_for_copies(&mut *tx, &copied_page_ids, user_id).await?;

    let get_page_id = sqlx::query!("SELECT id FROM pages WHERE exam_id = $1;", copied_exam.id)
        .fetch_one(&mut *tx)
        .await?;

    Ok(Exam {
        courses: vec![], // no related courses on newly copied exam
        ends_at: copied_exam.ends_at,
        starts_at: copied_exam.starts_at,
        id: copied_exam.id,
        instructions: copied_exam.instructions,
        name: copied_exam.name,
        time_minutes: copied_exam.time_minutes,
        page_id: get_page_id.id,
        minimum_points_treshold: copied_exam.minimum_points_treshold,
        language: copied_exam
            .language
            .unwrap_or_else(|| parent_exam_fields.language.unwrap_or("en-US".to_string())),
        grade_manually: copied_exam.grade_manually,
    })
}

/// Points references inside copied block content at the copy.
///
/// Every copied row's id is `uuid_generate_v5(namespace_id, source_id)`; the id sets hold the ids of
/// the rows that were actually copied, so references to anything left behind can be told apart.
struct ContentRewrite<'a> {
    namespace_id: Uuid,
    source_course_id: Option<Uuid>,
    course_instance_id: Option<Uuid>,
    /// `(source slug, copy slug)`.
    course_slugs: Option<(&'a str, &'a str)>,
    exercise_ids: HashSet<Uuid>,
    chatbot_configuration_ids: HashSet<Uuid>,
    course_module_ids: HashSet<Uuid>,
    code_giveaway_ids: HashSet<Uuid>,
    consent_form_question_ids: HashSet<Uuid>,
    lti_link_ids: HashSet<Uuid>,
}

impl<'a> ContentRewrite<'a> {
    fn new(namespace_id: Uuid) -> Self {
        Self {
            namespace_id,
            source_course_id: None,
            course_instance_id: None,
            course_slugs: None,
            exercise_ids: HashSet::new(),
            chatbot_configuration_ids: HashSet::new(),
            course_module_ids: HashSet::new(),
            code_giveaway_ids: HashSet::new(),
            consent_form_question_ids: HashSet::new(),
            lti_link_ids: HashSet::new(),
        }
    }

    /// The copy of the row `source_id` names, if that row was copied into `copied_ids`.
    fn copy_of(&self, copied_ids: &HashSet<Uuid>, source_id: &Value) -> Option<Value> {
        let source_id = Uuid::parse_str(source_id.as_str()?).ok()?;
        let copied_id = Uuid::new_v5(&self.namespace_id, source_id.to_string().as_bytes());
        copied_ids
            .contains(&copied_id)
            .then(|| Value::String(copied_id.to_string()))
    }

    fn rewrite_content(&self, content: &Value) -> Value {
        match content {
            Value::Array(blocks) => Value::Array(self.rewrite_blocks(blocks.clone())),
            other => other.clone(),
        }
    }

    fn rewrite_blocks(&self, blocks: Vec<Value>) -> Vec<Value> {
        blocks
            .into_iter()
            .filter_map(|block| self.rewrite_block(block))
            .collect()
    }

    /// `None` drops the block.
    fn rewrite_block(&self, mut block: Value) -> Option<Value> {
        let name = block["name"].as_str().unwrap_or_default().to_string();
        if name == "moocfi/research-consent-question"
            && let Some(copied_id) =
                self.copy_of(&self.consent_form_question_ids, &block["clientId"])
        {
            block["clientId"] = copied_id;
        }
        if let Some(attributes) = block.get_mut("attributes").and_then(Value::as_object_mut) {
            match name.as_str() {
                // The exercise was left behind, so the block could only render as broken.
                "moocfi/exercise" => {
                    if let Some(source_id) = attributes.get("id").filter(|id| id.is_string()) {
                        let copied_id = self.copy_of(&self.exercise_ids, source_id)?;
                        attributes.insert("id".to_string(), copied_id);
                    }
                }
                // The same goes for a tool whose link was deleted.
                LTI_TOOL_BLOCK => {
                    if let Some(source_id) = attributes
                        .get(LINK_ID_ATTRIBUTE)
                        .filter(|id| id.is_string())
                    {
                        let copied_id = self.copy_of(&self.lti_link_ids, source_id)?;
                        attributes.insert(LINK_ID_ATTRIBUTE.to_string(), copied_id);
                    }
                }
                "moocfi/chatbot" => {
                    if let Some(copied_id) = attributes
                        .get("chatbotConfigurationId")
                        .and_then(|id| self.copy_of(&self.chatbot_configuration_ids, id))
                    {
                        attributes.insert("chatbotConfigurationId".to_string(), copied_id);
                    }
                    if let Some(source_course_id) = self.source_course_id
                        && attributes.get("courseId").and_then(Value::as_str)
                            == Some(source_course_id.to_string().as_str())
                    {
                        attributes.insert(
                            "courseId".to_string(),
                            Value::String(self.namespace_id.to_string()),
                        );
                    }
                }
                "moocfi/conditional-block" => {
                    if let Some(Value::Array(module_ids)) = attributes.get_mut("module_completion")
                    {
                        for module_id in module_ids.iter_mut() {
                            if let Some(copied_id) =
                                self.copy_of(&self.course_module_ids, module_id)
                            {
                                *module_id = copied_id;
                            }
                        }
                    }
                    // Instances are not copied. Requiring the copy's instance keeps the content
                    // gated and shows the condition in the editor, where a source id would not.
                    if let Some(course_instance_id) = self.course_instance_id
                        && let Some(Value::Array(instance_ids)) =
                            attributes.get_mut("instance_enrollment")
                        && !instance_ids.is_empty()
                    {
                        *instance_ids = vec![Value::String(course_instance_id.to_string())];
                    }
                }
                "moocfi/code-giveaway" => {
                    if let Some(copied_id) = attributes
                        .get("code_giveaway_id")
                        .and_then(|id| self.copy_of(&self.code_giveaway_ids, id))
                    {
                        attributes.insert("code_giveaway_id".to_string(), copied_id);
                    }
                }
                _ => {}
            }
            if let Some((source_slug, copy_slug)) = self.course_slugs {
                for (key, value) in attributes.iter_mut() {
                    rewrite_course_links(value, Some(key), source_slug, copy_slug);
                }
            }
        }
        if let Some(Value::Array(inner_blocks)) = block.get_mut("innerBlocks") {
            *inner_blocks = self.rewrite_blocks(std::mem::take(inner_blocks));
        }
        Some(block)
    }
}

/// Rewrites `/courses/<source_slug>` link targets in content: whole `url`/`href` attributes, and
/// `href` values inside HTML strings. Visible text is left alone.
pub(crate) fn rewrite_course_links_in_content(
    content: &mut Value,
    source_slug: &str,
    copy_slug: &str,
) {
    rewrite_course_links(content, None, source_slug, copy_slug);
}

/// [rewrite_course_links_in_content] for `value` found under the attribute `key`.
fn rewrite_course_links(value: &mut Value, key: Option<&str>, source_slug: &str, copy_slug: &str) {
    match value {
        Value::String(text) => {
            if !text.contains(&format!("/courses/{source_slug}")) {
                return;
            }
            *text = if matches!(key, Some("url" | "href")) {
                rewrite_course_path(text, source_slug, copy_slug)
            } else {
                rewrite_html_hrefs(text, source_slug, copy_slug)
            };
        }
        Value::Array(items) => {
            for item in items {
                rewrite_course_links(item, None, source_slug, copy_slug);
            }
        }
        Value::Object(fields) => {
            for (field_key, field_value) in fields.iter_mut() {
                rewrite_course_links(field_value, Some(field_key), source_slug, copy_slug);
            }
        }
        _ => {}
    }
}

fn rewrite_html_hrefs(html: &str, source_slug: &str, copy_slug: &str) -> String {
    let mut rewritten = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(attribute_start) = rest.find("href=") {
        let quote_start = attribute_start + "href=".len();
        let Some(quote) = rest[quote_start..]
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''))
        else {
            rewritten.push_str(&rest[..quote_start]);
            rest = &rest[quote_start..];
            continue;
        };
        let target_start = quote_start + quote.len_utf8();
        let Some(target_len) = rest[target_start..].find(quote) else {
            break;
        };
        let target_end = target_start + target_len;
        rewritten.push_str(&rest[..target_start]);
        rewritten.push_str(&rewrite_course_path(
            &rest[target_start..target_end],
            source_slug,
            copy_slug,
        ));
        rest = &rest[target_end..];
    }
    rewritten.push_str(rest);
    rewritten
}

fn rewrite_course_path(target: &str, source_slug: &str, copy_slug: &str) -> String {
    let source_path = format!("/courses/{source_slug}");
    let mut rewritten = String::with_capacity(target.len());
    let mut rest = target;
    while let Some(path_start) = rest.find(&source_path) {
        let path_end = path_start + source_path.len();
        let ends_at_slug = rest[path_end..]
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '/' | '?' | '#' | '"'));
        rewritten.push_str(&rest[..path_start]);
        if ends_at_slug {
            rewritten.push_str("/courses/");
            rewritten.push_str(copy_slug);
        } else {
            rewritten.push_str(&source_path);
        }
        rest = &rest[path_end..];
    }
    rewritten.push_str(rest);
    rewritten
}

async fn rewrite_page_contents(
    tx: &mut PgConnection,
    page_contents: HashMap<Uuid, Value>,
    content_rewrite: &ContentRewrite<'_>,
) -> ModelResult<()> {
    let (ids, contents) = changed_rows(page_contents, |content| {
        content_rewrite.rewrite_content(content)
    });
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE pages
SET content = rewritten.content
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, content)
WHERE pages.id = rewritten.id;
            ",
            &ids,
            &contents
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// The ids and rewritten values of the rows whose value `rewrite` changes.
fn changed_rows<T: PartialEq>(
    rows: impl IntoIterator<Item = (Uuid, T)>,
    rewrite: impl Fn(&T) -> T,
) -> (Vec<Uuid>, Vec<T>) {
    rows.into_iter()
        .filter_map(|(id, value)| {
            let rewritten = rewrite(&value);
            (rewritten != value).then_some((id, rewritten))
        })
        .unzip()
}

/// Applies `content_rewrite` to the copied course's block content and links outside pages.
async fn rewrite_course_texts(
    tx: &mut PgConnection,
    course_id: Uuid,
    content_rewrite: &ContentRewrite<'_>,
) -> ModelResult<()> {
    let assignments = sqlx::query!(
        "
SELECT t.id,
  t.assignment
FROM exercise_tasks t
  JOIN exercise_slides s ON s.id = t.exercise_slide_id
  JOIN exercises e ON e.id = s.exercise_id
WHERE e.course_id = $1
  AND t.deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, assignments) = changed_rows(
        assignments
            .into_iter()
            .map(|task| (task.id, task.assignment)),
        |assignment| content_rewrite.rewrite_content(assignment),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE exercise_tasks
SET assignment = rewritten.assignment
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, assignment)
WHERE exercise_tasks.id = rewritten.id;
            ",
            &ids,
            &assignments
        )
        .execute(&mut *tx)
        .await?;
    }

    let review_instructions = sqlx::query!(
        "
SELECT id,
  review_instructions
FROM peer_or_self_review_configs
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, review_instructions) = changed_rows(
        review_instructions
            .into_iter()
            .filter_map(|config| Some((config.id, config.review_instructions?))),
        |instructions| content_rewrite.rewrite_content(instructions),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE peer_or_self_review_configs
SET review_instructions = rewritten.review_instructions
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, review_instructions)
WHERE peer_or_self_review_configs.id = rewritten.id;
            ",
            &ids,
            &review_instructions
        )
        .execute(&mut *tx)
        .await?;
    }

    let research_forms = sqlx::query!(
        "
SELECT id,
  content
FROM course_specific_research_consent_forms
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, contents) = changed_rows(
        research_forms
            .into_iter()
            .map(|form| (form.id, form.content)),
        |content| content_rewrite.rewrite_content(content),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE course_specific_research_consent_forms
SET content = rewritten.content
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, content)
WHERE course_specific_research_consent_forms.id = rewritten.id;
            ",
            &ids,
            &contents
        )
        .execute(&mut *tx)
        .await?;
    }

    let email_templates = sqlx::query!(
        "
SELECT id,
  content
FROM email_templates
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, contents) = changed_rows(
        email_templates
            .into_iter()
            .filter_map(|template| Some((template.id, template.content?))),
        |content| content_rewrite.rewrite_content(content),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE email_templates
SET content = rewritten.content
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, content)
WHERE email_templates.id = rewritten.id;
            ",
            &ids,
            &contents
        )
        .execute(&mut *tx)
        .await?;
    }

    let partners_blocks = sqlx::query!(
        "
SELECT id,
  content
FROM partners_blocks
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, contents) = changed_rows(
        partners_blocks
            .into_iter()
            .filter_map(|partners_block| Some((partners_block.id, partners_block.content?))),
        |content| content_rewrite.rewrite_content(content),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE partners_blocks
SET content = rewritten.content
FROM UNNEST($1::uuid [], $2::jsonb []) AS rewritten(id, content)
WHERE partners_blocks.id = rewritten.id;
            ",
            &ids,
            &contents
        )
        .execute(&mut *tx)
        .await?;
    }

    let Some((source_slug, copy_slug)) = content_rewrite.course_slugs else {
        return Ok(());
    };

    let checkbox_texts = sqlx::query!(
        "
SELECT id,
  text_html
FROM course_custom_privacy_policy_checkbox_texts
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, texts) = changed_rows(
        checkbox_texts
            .into_iter()
            .map(|checkbox_text| (checkbox_text.id, checkbox_text.text_html)),
        |text_html| rewrite_html_hrefs(text_html, source_slug, copy_slug),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE course_custom_privacy_policy_checkbox_texts
SET text_html = rewritten.text_html
FROM UNNEST($1::uuid [], $2::text []) AS rewritten(id, text_html)
WHERE course_custom_privacy_policy_checkbox_texts.id = rewritten.id;
            ",
            &ids,
            &texts
        )
        .execute(&mut *tx)
        .await?;
    }

    let privacy_links = sqlx::query!(
        "
SELECT id,
  url
FROM privacy_links
WHERE course_id = $1
  AND deleted_at IS NULL;
        ",
        course_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, urls) = changed_rows(
        privacy_links
            .into_iter()
            .map(|privacy_link| (privacy_link.id, privacy_link.url)),
        |url| rewrite_course_path(url, source_slug, copy_slug),
    );
    if !ids.is_empty() {
        sqlx::query!(
            "
UPDATE privacy_links
SET url = rewritten.url
FROM UNNEST($1::uuid [], $2::text []) AS rewritten(id, url)
WHERE privacy_links.id = rewritten.id;
            ",
            &ids,
            &urls
        )
        .execute(&mut *tx)
        .await?;
    }

    Ok(())
}

/// Records each copied page's final state as its first history entry, as saving it in the CMS
/// would. The chatbot syncer only indexes pages that have one.
async fn insert_page_history_for_copies(
    tx: &mut PgConnection,
    page_ids: &[Uuid],
    author_user_id: Uuid,
) -> ModelResult<()> {
    for page_id in page_ids {
        let page = pages::get_page_with_exercises(&mut *tx, *page_id).await?;
        page_history::insert(
            &mut *tx,
            PKeyPolicy::Generate,
            page.page.id,
            &page.page.title,
            &PageHistoryContent {
                content: page.page.content,
                exercises: page.exercises,
                exercise_slides: page.exercise_slides,
                exercise_tasks: page.exercise_tasks,
                peer_or_self_review_configs: page.peer_or_self_review_configs,
                peer_or_self_review_questions: page.peer_or_self_review_questions,
            },
            HistoryChangeReason::PageSaved,
            crate::entity_history::HistoryAuthor::user(author_user_id),
            None,
        )
        .await?;
    }
    Ok(())
}

/// Skips pages of deleted chapters: chapter deletion once left the pages in place.
async fn copy_course_pages_and_return_contents(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_course_id: Uuid,
    target_clg_id: Uuid,
    same_clg: bool,
) -> ModelResult<HashMap<Uuid, Value>> {
    // Copy course pages. At this point, exercise ids in content will point to old course's exercises.
    let contents = sqlx::query!(
        "
WITH src AS (
  SELECT p.*,
    CASE
      WHEN $4 THEN p.page_language_group_id
      ELSE uuid_generate_v5($3, p.page_language_group_id::text)
    END AS tgt_plg_id
  FROM pages p
  WHERE p.course_id = $2
    AND p.deleted_at IS NULL
    AND (
      p.chapter_id IS NULL
      OR EXISTS (
        SELECT 1
        FROM chapters c
        WHERE c.id = uuid_generate_v5($1, p.chapter_id::text)
      )
    )
),
ins_plg AS (
  INSERT INTO page_language_groups (id, course_language_group_id)
  SELECT DISTINCT tgt_plg_id,
    $3
  FROM src
  WHERE NOT $4
    AND tgt_plg_id IS NOT NULL ON CONFLICT (id) DO NOTHING
)
INSERT INTO pages (
    id,
    course_id,
    content,
    url_path,
    title,
    chapter_id,
    order_number,
    copied_from,
    content_search_language,
    page_language_group_id,
    hidden
  )
SELECT uuid_generate_v5($1, src.id::text),
  $1,
  src.content,
  src.url_path,
  src.title,
  uuid_generate_v5($1, src.chapter_id::text),
  src.order_number,
  src.id,
  src.content_search_language,
  src.tgt_plg_id,
  src.hidden
FROM src
RETURNING id,
  content;
        ",
        namespace_id,
        parent_course_id,
        target_clg_id,
        same_clg,
    )
    .fetch_all(tx)
    .await?
    .into_iter()
    .map(|record| (record.id, record.content))
    .collect();

    Ok(contents)
}

async fn copy_exam_pages_and_return_contents(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_exam_id: Uuid,
) -> ModelResult<HashMap<Uuid, Value>> {
    let contents = sqlx::query!(
        "
INSERT INTO pages (
    id,
    exam_id,
    content,
    url_path,
    title,
    chapter_id,
    order_number,
    copied_from,
    content_search_language,
    hidden
  )
SELECT uuid_generate_v5($1, id::text),
  $1,
  content,
  url_path,
  title,
  NULL,
  order_number,
  id,
  content_search_language,
  hidden
FROM pages
WHERE (exam_id = $2)
  AND deleted_at IS NULL
RETURNING id,
  content;
        ",
        namespace_id,
        parent_exam_id
    )
    .fetch_all(tx)
    .await?
    .into_iter()
    .map(|record| (record.id, record.content))
    .collect();

    Ok(contents)
}

/// A chapter whose front page was not copied is left without one.
async fn set_chapter_front_pages(tx: &mut PgConnection, namespace_id: Uuid) -> ModelResult<()> {
    // Update front_page_id of chapters now that new pages exist.
    sqlx::query!(
        "
UPDATE chapters c
SET front_page_id = (
    SELECT p.id
    FROM pages p
    WHERE p.id = uuid_generate_v5(c.course_id, c.front_page_id::text)
  )
WHERE c.course_id = $1
  AND c.front_page_id IS NOT NULL;
            ",
        namespace_id,
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}

/// Returns the ids of the copied modules.
async fn copy_course_modules(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    let copied_ids = sqlx::query!(
        "
INSERT INTO course_modules (
    id,
    course_id,
    name,
    order_number,
    copied_from,
    completion_method,
    automatic_completion_number_of_exercises_attempted_treshold,
    automatic_completion_number_of_points_treshold,
    exam_requirement,
    exam_location_description,
    certification_enabled,
    credit_registration_route,
    completion_registration_link_override,
    ects_credits,
    uh_course_code,
    chapter_unlock_points_percentage,
    requirement_scope,
    chapter_points_percentage_threshold,
    chapter_exercises_attempted_percentage_threshold
  )
SELECT uuid_generate_v5($1, id::text),
  $1,
  name,
  order_number,
  id,
  completion_method,
  automatic_completion_number_of_exercises_attempted_treshold,
  automatic_completion_number_of_points_treshold,
  exam_requirement,
  exam_location_description,
  certification_enabled,
  credit_registration_route,
  completion_registration_link_override,
  ects_credits,
  uh_course_code,
  chapter_unlock_points_percentage,
  requirement_scope,
  chapter_points_percentage_threshold,
  chapter_exercises_attempted_percentage_threshold
FROM course_modules
WHERE course_id = $2
  AND deleted_at IS NULL
RETURNING id
        ",
        new_course_id,
        old_course_id,
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();
    Ok(copied_ids)
}

/// After this one `set_chapter_front_pages` needs to be called to get these to point to the correct front pages.
async fn copy_course_chapters(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO chapters (
    id,
    name,
    course_id,
    chapter_number,
    front_page_id,
    opens_at,
    chapter_image_path,
    copied_from,
    course_module_id,
    color,
    deadline,
    unlock_points_percentage_override,
    completion_points_percentage_override
  )
SELECT uuid_generate_v5($1, id::text),
  name,
  $1,
  chapter_number,
  front_page_id,
  opens_at,
  chapter_image_path,
  id,
  uuid_generate_v5($1, course_module_id::text),
  color,
  deadline,
  unlock_points_percentage_override,
  completion_points_percentage_override
FROM chapters
WHERE (course_id = $2)
  AND deleted_at IS NULL;
    ",
        namespace_id,
        parent_course_id
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}

/// Copies the exercises of the copied pages and returns the copies' ids.
///
/// Exercises take their page's chapter, since `exercises.chapter_id` can be stale after a page
/// moved between chapters.
async fn copy_course_exercises(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    src_course_id: Uuid,
    target_clg_id: Uuid,
    same_clg: bool,
) -> ModelResult<HashSet<Uuid>> {
    let copied_ids = sqlx::query!(
        r#"
WITH src AS (
  SELECT e.*,
    copied_page.chapter_id AS tgt_chapter_id,
    CASE
      WHEN $4 THEN e.exercise_language_group_id
      ELSE uuid_generate_v5($3, e.id::text)
    END AS tgt_elg_id
  FROM exercises e
    JOIN pages copied_page ON copied_page.id = uuid_generate_v5($1, e.page_id::text)
  WHERE e.course_id = $2
    AND e.deleted_at IS NULL
),
ins_elg AS (
  INSERT INTO exercise_language_groups (id, course_language_group_id)
  SELECT DISTINCT tgt_elg_id,
    $3
  FROM src
  WHERE NOT $4 ON CONFLICT (id) DO NOTHING
),
ins_exercises AS (
  INSERT INTO exercises (
      id,
      course_id,
      name,
      deadline,
      page_id,
      score_maximum,
      order_number,
      chapter_id,
      copied_from,
      exercise_language_group_id,
      max_tries_per_slide,
      limit_number_of_tries,
      needs_peer_review,
      use_course_default_peer_or_self_review_config,
      needs_self_review,
      teacher_reviews_answer_after_locking,
      uses_lti_tool
    )
  SELECT uuid_generate_v5($1, src.id::text),
    $1,
    src.name,
    src.deadline,
    uuid_generate_v5($1, src.page_id::text),
    src.score_maximum,
    src.order_number,
    src.tgt_chapter_id,
    src.id,
    src.tgt_elg_id,
    src.max_tries_per_slide,
    src.limit_number_of_tries,
    src.needs_peer_review,
    src.use_course_default_peer_or_self_review_config,
    src.needs_self_review,
    src.teacher_reviews_answer_after_locking,
    src.uses_lti_tool
  FROM src
  RETURNING id
)
SELECT id
FROM ins_exercises;
        "#,
        new_course_id,
        src_course_id,
        target_clg_id,
        same_clg,
    )
    .fetch_all(tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();

    Ok(copied_ids)
}

/// Copies the exercises of the copied exam pages and returns the copies' ids.
async fn copy_exam_exercises(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_exam_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    let copied_ids = sqlx::query!(
        "
INSERT INTO exercises (
    id,
    exam_id,
    name,
    deadline,
    page_id,
    score_maximum,
    order_number,
    chapter_id,
    copied_from,
    max_tries_per_slide,
    limit_number_of_tries,
    needs_peer_review,
    use_course_default_peer_or_self_review_config,
    needs_self_review,
    teacher_reviews_answer_after_locking
  )
SELECT uuid_generate_v5($1, e.id::text),
  $1,
  e.name,
  e.deadline,
  copied_page.id,
  e.score_maximum,
  e.order_number,
  NULL,
  e.id,
  e.max_tries_per_slide,
  e.limit_number_of_tries,
  e.needs_peer_review,
  e.use_course_default_peer_or_self_review_config,
  e.needs_self_review,
  e.teacher_reviews_answer_after_locking
FROM exercises e
  JOIN pages copied_page ON copied_page.id = uuid_generate_v5($1, e.page_id::text)
WHERE e.exam_id = $2
  AND e.deleted_at IS NULL
RETURNING id;
            ",
        namespace_id,
        parent_exam_id
    )
    .fetch_all(tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();

    Ok(copied_ids)
}

/// Copies the links, except those of exercises that were not copied, and returns the ids of the
/// copies. They open once their tool is available in the new course.
async fn copy_lti_tool_resource_links(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    src_course_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    let copied_ids = sqlx::query!(
        "
INSERT INTO lti_tool_resource_links (
    id,
    lti_tool_registration_id,
    course_id,
    placement,
    exercise_id,
    title,
    description,
    target_link_uri,
    custom_parameters,
    opens_in_new_window
  )
SELECT uuid_generate_v5($1, rl.id::text),
  rl.lti_tool_registration_id,
  c.id,
  rl.placement,
  copied_exercise.id,
  rl.title,
  rl.description,
  rl.target_link_uri,
  rl.custom_parameters,
  rl.opens_in_new_window
FROM lti_tool_resource_links rl
  JOIN courses c ON c.id = $1
  LEFT JOIN exercises copied_exercise ON copied_exercise.id = uuid_generate_v5($1, rl.exercise_id::text)
WHERE rl.course_id = $2
  AND (rl.placement <> 'exercise' OR copied_exercise.id IS NOT NULL)
  AND rl.deleted_at IS NULL
RETURNING id;
        ",
        new_course_id,
        src_course_id
    )
    .fetch_all(tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();

    Ok(copied_ids)
}

async fn copy_exercise_slides(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO exercise_slides (id, exercise_id, order_number)
SELECT uuid_generate_v5($1, s.id::text),
  copied_exercise.id,
  s.order_number
FROM exercise_slides s
  JOIN exercises e ON e.id = s.exercise_id
  JOIN exercises copied_exercise ON copied_exercise.id = uuid_generate_v5($1, s.exercise_id::text)
WHERE (e.course_id = $2 OR e.exam_id = $2)
  AND s.deleted_at IS NULL;
            ",
        namespace_id,
        parent_id
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}

async fn copy_exercise_tasks(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    // The inner cast gives the canonical form of an LTI task's link id, so the result is the id that
    // copy_lti_tool_resource_links gave the copied link. It fails on a bad or missing id.
    sqlx::query!(
        "
INSERT INTO exercise_tasks (
    id,
    exercise_slide_id,
    exercise_type,
    assignment,
    private_spec,
    public_spec,
    model_solution_spec,
    order_number,
    copied_from,
    repository_exercise_id,
    repository_exercise_checksum
  )
SELECT uuid_generate_v5($1, t.id::text),
  copied_slide.id,
  t.exercise_type,
  t.assignment,
  CASE
    WHEN t.exercise_type = 'lti-tool' THEN jsonb_build_object(
      'lti_tool_resource_link_id',
      uuid_generate_v5(
        $1,
        COALESCE(t.private_spec->>'lti_tool_resource_link_id', '')::uuid::text
      )
    )
    ELSE t.private_spec
  END,
  CASE
    WHEN t.exercise_type = 'lti-tool' THEN jsonb_build_object(
      'lti_tool_resource_link_id',
      uuid_generate_v5(
        $1,
        COALESCE(t.public_spec->>'lti_tool_resource_link_id', '')::uuid::text
      )
    )
    ELSE t.public_spec
  END,
  t.model_solution_spec,
  t.order_number,
  t.id,
  t.repository_exercise_id,
  t.repository_exercise_checksum
FROM exercise_tasks t
  JOIN exercise_slides s ON s.id = t.exercise_slide_id
  JOIN exercises e ON e.id = s.exercise_id
  JOIN exercise_slides copied_slide ON copied_slide.id = uuid_generate_v5($1, t.exercise_slide_id::text)
WHERE (e.course_id = $2 OR e.exam_id = $2)
  AND t.deleted_at IS NULL;
    ",
        namespace_id,
        parent_id,
    )
    .execute(&mut *tx)
    .await?;

    // The copied specs name the same stored files as the originals, so the copy has to declare
    // them too. Otherwise only the original task declares them, and editing or deleting the
    // original leaves the copy serving files the reaper is free to delete.
    sqlx::query!(
        "
INSERT INTO exercise_task_spec_files (exercise_task_id, file_upload_id, spec_kind)
SELECT copied_task.id,
  f.file_upload_id,
  f.spec_kind
FROM exercise_task_spec_files f
  JOIN exercise_tasks t ON t.id = f.exercise_task_id
  JOIN exercise_slides s ON s.id = t.exercise_slide_id
  JOIN exercises e ON e.id = s.exercise_id
  JOIN exercise_tasks copied_task ON copied_task.id = uuid_generate_v5($1, f.exercise_task_id::text)
WHERE (e.course_id = $2 OR e.exam_id = $2)
  AND f.deleted_at IS NULL;
    ",
        namespace_id,
        parent_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

pub async fn copy_user_permissions(
    conn: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
    user_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO roles (
    id,
    user_id,
    organization_id,
    course_id,
    role
  )
SELECT uuid_generate_v5($2, id::text),
  user_id,
  organization_id,
  $2,
  role
FROM roles
WHERE (course_id = $1)
AND NOT (user_id = $3)
AND deleted_at IS NULL;
    ",
        old_course_id,
        new_course_id,
        user_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

async fn copy_peer_or_self_review_configs(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    // Matched on the exercise's course, not the config's: older configs can carry the course_id of
    // the course their exercise block was pasted from.
    sqlx::query!(
        "
INSERT INTO peer_or_self_review_configs (
    id,
    course_id,
    exercise_id,
    peer_reviews_to_give,
    peer_reviews_to_receive,
    processing_strategy,
    accepting_threshold,
    manual_review_cutoff_in_days,
    points_are_all_or_nothing,
    review_instructions,
    reset_answer_if_zero_points_from_review
  )
SELECT uuid_generate_v5($1, posrc.id::text),
  $1,
  copied_exercise.id,
  posrc.peer_reviews_to_give,
  posrc.peer_reviews_to_receive,
  posrc.processing_strategy,
  posrc.accepting_threshold,
  posrc.manual_review_cutoff_in_days,
  posrc.points_are_all_or_nothing,
  posrc.review_instructions,
  posrc.reset_answer_if_zero_points_from_review
FROM peer_or_self_review_configs posrc
  LEFT JOIN exercises e ON (e.id = posrc.exercise_id)
  LEFT JOIN exercises copied_exercise ON (
    copied_exercise.id = uuid_generate_v5($1, posrc.exercise_id::text)
  )
WHERE posrc.deleted_at IS NULL
  AND (
    (
      posrc.exercise_id IS NULL
      AND posrc.course_id = $2
    )
    OR (
      e.course_id = $2
      AND copied_exercise.id IS NOT NULL
    )
  );
    ",
        namespace_id,
        parent_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_peer_or_self_review_questions(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO peer_or_self_review_questions (
    id,
    peer_or_self_review_config_id,
    order_number,
    question,
    question_type,
    answer_required,
    weight
  )
SELECT uuid_generate_v5($1, q.id::text),
  copied_config.id,
  q.order_number,
  q.question,
  q.question_type,
  q.answer_required,
  q.weight
FROM peer_or_self_review_questions q
  JOIN peer_or_self_review_configs posrc ON (posrc.id = q.peer_or_self_review_config_id)
  JOIN peer_or_self_review_configs copied_config ON (
    copied_config.id = uuid_generate_v5($1, q.peer_or_self_review_config_id::text)
  )
  LEFT JOIN exercises e ON (e.id = posrc.exercise_id)
WHERE q.deleted_at IS NULL
  AND (
    posrc.course_id = $2
    OR e.course_id = $2
  );
    ",
        namespace_id,
        parent_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_material_references(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    // Copy material references
    sqlx::query!(
        "
INSERT INTO material_references (
    citation_key,
    course_id,
    id,
    reference
)
SELECT citation_key,
  $1,
  uuid_generate_v5($1, id::text),
  reference
FROM material_references
WHERE course_id = $2
AND deleted_at IS NULL;
    ",
        namespace_id,
        parent_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_glossary_entries(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO glossary (
    id,
    course_id,
    term,
    definition
  )
SELECT uuid_generate_v5($1, id::text),
  $1,
  term,
  definition
FROM glossary
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_certificate_configurations_and_requirements(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO certificate_configurations (
    id,
    background_svg_file_upload_id,
    background_svg_path,
    certificate_date_font_size,
    certificate_date_text_anchor,
    certificate_date_text_color,
    certificate_date_x_pos,
    certificate_date_y_pos,
    certificate_grade_font_size,
    certificate_grade_text_anchor,
    certificate_grade_text_color,
    certificate_grade_x_pos,
    certificate_grade_y_pos,
    certificate_locale,
    certificate_owner_name_font_size,
    certificate_owner_name_text_anchor,
    certificate_owner_name_text_color,
    certificate_owner_name_x_pos,
    certificate_owner_name_y_pos,
    certificate_validate_url_font_size,
    certificate_validate_url_text_anchor,
    certificate_validate_url_text_color,
    certificate_validate_url_x_pos,
    certificate_validate_url_y_pos,
    overlay_svg_file_upload_id,
    overlay_svg_path,
    paper_size,
    render_certificate_grade
  )
SELECT uuid_generate_v5($1, id::text),
  background_svg_file_upload_id,
  background_svg_path,
  certificate_date_font_size,
  certificate_date_text_anchor,
  certificate_date_text_color,
  certificate_date_x_pos,
  certificate_date_y_pos,
  certificate_grade_font_size,
  certificate_grade_text_anchor,
  certificate_grade_text_color,
  certificate_grade_x_pos,
  certificate_grade_y_pos,
  certificate_locale,
  certificate_owner_name_font_size,
  certificate_owner_name_text_anchor,
  certificate_owner_name_text_color,
  certificate_owner_name_x_pos,
  certificate_owner_name_y_pos,
  certificate_validate_url_font_size,
  certificate_validate_url_text_anchor,
  certificate_validate_url_text_color,
  certificate_validate_url_x_pos,
  certificate_validate_url_y_pos,
  overlay_svg_file_upload_id,
  overlay_svg_path,
  paper_size,
  render_certificate_grade
FROM certificate_configurations
WHERE id IN (
    SELECT certificate_configuration_id
    FROM certificate_configuration_to_requirements cctr
      JOIN course_modules cm ON cctr.course_module_id = cm.id
    WHERE cm.course_id = $2
      AND cctr.deleted_at IS NULL
      AND cm.deleted_at IS NULL
  )
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        "
INSERT INTO certificate_configuration_to_requirements (
    id,
    certificate_configuration_id,
    course_module_id
  )
SELECT uuid_generate_v5($1, cctr.id::text),
  uuid_generate_v5($1, cctr.certificate_configuration_id::text),
  uuid_generate_v5($1, cctr.course_module_id::text)
FROM certificate_configuration_to_requirements cctr
  JOIN course_modules cm ON cctr.course_module_id = cm.id
  JOIN certificate_configurations cc ON cctr.certificate_configuration_id = cc.id
WHERE cm.course_id = $2
  AND cctr.deleted_at IS NULL
  AND cm.deleted_at IS NULL
  AND cc.deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}

/// Returns the ids of the copied configurations.
async fn copy_chatbot_configurations(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    let copied_ids = sqlx::query!(
        "
INSERT INTO chatbot_configurations (
    id,
    course_id,
    chatbot_name,
    initial_message,
    prompt,
    use_azure_search,
    maintain_azure_search_index,
    use_semantic_reranking,
    hide_citations,
    temperature,
    top_p,
    presence_penalty,
    frequency_penalty,
    max_output_tokens,
    daily_tokens_per_user,
    weekly_tokens_per_user,
    default_chatbot,
    enabled_to_students,
    model_id,
    enabled_tool_categories,
    verbosity,
    reasoning_effort,
    suggest_next_messages,
    initial_suggested_messages,
    publicly_accessible,
    embeddable
  )
SELECT
  uuid_generate_v5($1, id::text),
  $1,
  chatbot_name,
  initial_message,
  prompt,
  use_azure_search,
  maintain_azure_search_index,
  use_semantic_reranking,
  hide_citations,
  temperature,
  top_p,
  presence_penalty,
  frequency_penalty,
  max_output_tokens,
  daily_tokens_per_user,
  weekly_tokens_per_user,
  default_chatbot,
  enabled_to_students,
  model_id,
  enabled_tool_categories,
  verbosity,
  reasoning_effort,
  suggest_next_messages,
  initial_suggested_messages,
  publicly_accessible,
  embeddable
FROM chatbot_configurations
WHERE course_id = $2
  AND deleted_at IS NULL
RETURNING id;
        ",
        new_course_id,
        old_course_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();
    Ok(copied_ids)
}

async fn copy_cheater_thresholds(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO cheater_thresholds (id, course_module_id, duration_seconds)
SELECT uuid_generate_v5($1, ct.id::text),
  copied_module.id,
  ct.duration_seconds
FROM cheater_thresholds ct
  JOIN course_modules cm ON cm.id = ct.course_module_id
  JOIN course_modules copied_module ON copied_module.id = uuid_generate_v5($1, ct.course_module_id::text)
WHERE cm.course_id = $2
  AND ct.deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_course_custom_privacy_policy_checkbox_texts(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO course_custom_privacy_policy_checkbox_texts (id, course_id, text_slug, text_html)
SELECT uuid_generate_v5($1, id::text),
  $1,
  text_slug,
  text_html
FROM course_custom_privacy_policy_checkbox_texts
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Copies the repositories with their exercises, which share the source's archives, and points the
/// copied tasks at the copied exercises, so the copy can sync its repositories on its own.
/// Must run after [`copy_exercise_tasks`].
async fn copy_exercise_repositories(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO exercise_repositories (
    id,
    course_id,
    exam_id,
    url,
    branch,
    deploy_key,
    public_key,
    status,
    error_message,
    last_synced_at
  )
SELECT uuid_generate_v5($1, id::text),
  CASE
    WHEN course_id IS NOT NULL THEN $1
  END,
  CASE
    WHEN exam_id IS NOT NULL THEN $1
  END,
  url,
  branch,
  deploy_key,
  public_key,
  status,
  error_message,
  last_synced_at
FROM exercise_repositories
WHERE (
    course_id = $2
    OR exam_id = $2
  )
  AND deleted_at IS NULL;
        ",
        namespace_id,
        parent_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "
INSERT INTO repository_exercises (
    id,
    repository_id,
    part,
    name,
    checksum,
    archive_path,
    download_url,
    details
  )
SELECT uuid_generate_v5($1, re.id::text),
  uuid_generate_v5($1, re.repository_id::text),
  re.part,
  re.name,
  re.checksum,
  re.archive_path,
  re.download_url,
  re.details
FROM repository_exercises re
  JOIN exercise_repositories er ON er.id = re.repository_id
WHERE (
    er.course_id = $2
    OR er.exam_id = $2
  )
  AND er.deleted_at IS NULL
  AND re.deleted_at IS NULL;
        ",
        namespace_id,
        parent_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "
UPDATE exercise_tasks copied_task
SET repository_exercise_id = uuid_generate_v5($1, re.id::text)
FROM repository_exercises re
  JOIN exercise_repositories er ON er.id = re.repository_id
WHERE copied_task.repository_exercise_id = re.id
  AND (
    er.course_id = $2
    OR er.exam_id = $2
  )
  AND er.deleted_at IS NULL
  AND re.deleted_at IS NULL
  AND copied_task.id IN (
    SELECT uuid_generate_v5($1, t.id::text)
    FROM exercise_tasks t
      JOIN exercise_slides s ON s.id = t.exercise_slide_id
      JOIN exercises e ON e.id = s.exercise_id
    WHERE e.course_id = $2
      OR e.exam_id = $2
  );
        ",
        namespace_id,
        parent_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_partners_blocks(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO partners_blocks (id, course_id, content)
SELECT uuid_generate_v5($1, id::text),
  $1,
  content
FROM partners_blocks
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn copy_privacy_links(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO privacy_links (id, course_id, url, title)
SELECT uuid_generate_v5($1, id::text),
  $1,
  url,
  title
FROM privacy_links
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Returns the ids of the copied questions. The form content still names the source questions
/// until it goes through `ContentRewrite`.
async fn copy_research_consent_forms_and_questions(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    sqlx::query!(
        "
INSERT INTO course_specific_research_consent_forms (id, course_id, content)
SELECT uuid_generate_v5($1, id::text),
  $1,
  content
FROM course_specific_research_consent_forms
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;

    let copied_ids = sqlx::query!(
        "
INSERT INTO course_specific_consent_form_questions (
    id,
    course_id,
    research_consent_form_id,
    question
  )
SELECT uuid_generate_v5($1, q.id::text),
  $1,
  copied_form.id,
  q.question
FROM course_specific_consent_form_questions q
  JOIN course_specific_research_consent_forms copied_form ON (
    copied_form.id = uuid_generate_v5($1, q.research_consent_form_id::text)
  )
WHERE q.course_id = $2
  AND q.deleted_at IS NULL
RETURNING id;
        ",
        new_course_id,
        old_course_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();

    Ok(copied_ids)
}

async fn copy_email_templates(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO email_templates (
    id,
    course_id,
    content,
    subject,
    exercise_completions_threshold,
    points_threshold,
    language,
    email_template_type
  )
SELECT uuid_generate_v5($1, id::text),
  $1,
  content,
  subject,
  exercise_completions_threshold,
  points_threshold,
  language,
  email_template_type
FROM email_templates
WHERE course_id = $2
  AND deleted_at IS NULL;
        ",
        new_course_id,
        old_course_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Copies the giveaways without their codes and returns the copies' ids. Must run after the
/// modules and the research consent questions are copied.
async fn copy_code_giveaways(
    tx: &mut PgConnection,
    new_course_id: Uuid,
    old_course_id: Uuid,
) -> ModelResult<HashSet<Uuid>> {
    // A required consent question that was deleted cannot be answered, so the source giveaway can
    // never hand out codes; dropping the requirement would open the copy to everyone instead.
    let copied_ids = sqlx::query!(
        "
INSERT INTO code_giveaways (
    id,
    course_id,
    course_module_id,
    enabled,
    require_course_specific_consent_form_question_id,
    name
  )
SELECT uuid_generate_v5($1, cg.id::text),
  $1,
  copied_module.id,
  cg.enabled
  AND (
    cg.require_course_specific_consent_form_question_id IS NULL
    OR copied_question.id IS NOT NULL
  ),
  copied_question.id,
  cg.name
FROM code_giveaways cg
  LEFT JOIN course_modules copied_module ON (
    copied_module.id = uuid_generate_v5($1, cg.course_module_id::text)
  )
  LEFT JOIN course_specific_consent_form_questions copied_question ON (
    copied_question.id = uuid_generate_v5(
      $1,
      cg.require_course_specific_consent_form_question_id::text
    )
  )
WHERE cg.course_id = $2
  AND cg.deleted_at IS NULL
RETURNING id;
        ",
        new_course_id,
        old_course_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|record| record.id)
    .collect();
    Ok(copied_ids)
}

/// The copies share the stored audio files with the source pages.
async fn copy_page_audio_files(
    tx: &mut PgConnection,
    namespace_id: Uuid,
    parent_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO page_audio_files (id, page_id, path, mime_type)
SELECT uuid_generate_v5($1, a.id::text),
  copied_page.id,
  a.path,
  a.mime_type
FROM page_audio_files a
  JOIN pages p ON p.id = a.page_id
  JOIN pages copied_page ON copied_page.id = uuid_generate_v5($1, a.page_id::text)
WHERE (p.course_id = $2 OR p.exam_id = $2)
  AND a.deleted_at IS NULL;
        ",
        namespace_id,
        parent_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::lti_tool_resource_links::{
        self, LtiToolPlacement, LtiToolResourceLink, LtiToolResourceLinkSettings,
        NewLtiToolResourceLink,
    };
    use crate::lti::{LtiRegistrationState, lti_tool_registrations, lti_tool_resource_link_users};
    use crate::{exercise_tasks::ExerciseTask, pages::Page, test_helper::*};
    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn elg_preserved_when_same_course_language_group() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m,
                     :chapter, :page, :exercise);
        let original_ex = crate::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();

        /* copy into THE SAME CLG via same_language_group = true */
        let new_meta = create_new_course(org, "fi-FI".into());
        let copied_course = copy_course(tx.as_mut(), course, &new_meta, true, user)
            .await
            .unwrap();

        let copied_ex = crate::exercises::get_exercises_by_course_id(tx.as_mut(), copied_course.id)
            .await
            .unwrap()
            .pop()
            .unwrap();

        assert_eq!(
            original_ex.exercise_language_group_id, copied_ex.exercise_language_group_id,
            "ELG must stay identical when CLG is unchanged"
        );
    }

    /// 2.  When we copy to a *different* CLG twice **with the same target id**,
    ///     every exercise must get the SAME deterministic ELG each time.
    #[tokio::test]
    async fn elg_deterministic_when_reusing_target_clg() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m,
                     :chapter, :page, exercise: _e);

        // Pre-create a brand-new CLG that both copies will use
        let reusable_clg =
            course_language_groups::insert(tx.as_mut(), PKeyPolicy::Generate, "reusable-clg")
                .await
                .unwrap();

        let meta1 = create_new_course(org, "en-US".into());
        let copy1 =
            copy_course_with_language_group(tx.as_mut(), course, reusable_clg, &meta1, user)
                .await
                .unwrap();

        let meta2 = {
            let mut nc = create_new_course(org, "pt-BR".into());
            nc.slug = "copied-course-2".into(); // ensure uniqueness
            nc
        };
        let copy2 =
            copy_course_with_language_group(tx.as_mut(), course, reusable_clg, &meta2, user)
                .await
                .unwrap();

        let ex1 = crate::exercises::get_exercises_by_course_id(tx.as_mut(), copy1.id)
            .await
            .unwrap()
            .pop()
            .unwrap();
        let ex2 = crate::exercises::get_exercises_by_course_id(tx.as_mut(), copy2.id)
            .await
            .unwrap()
            .pop()
            .unwrap();

        assert_ne!(ex1.course_id, ex2.course_id); // different copies
        assert_eq!(
            ex1.exercise_language_group_id, ex2.exercise_language_group_id,
            "ELG must be deterministic for the same (target CLG, src exercise)"
        );
    }

    #[tokio::test]
    async fn copies_course_as_different_course_language_group() {
        insert_data!(:tx, :user, :org, :course);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "en-US".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, false, user)
            .await
            .unwrap();
        assert_ne!(
            course.course_language_group_id,
            copied_course.course_language_group_id
        );
    }

    #[tokio::test]
    async fn copies_course_as_same_course_language_group() {
        insert_data!(:tx, :user, :org, :course);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "fi-FI".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        assert_eq!(
            course.course_language_group_id,
            copied_course.course_language_group_id
        );
    }

    /// A column missing from the copy's column list would give the copy the column default, per
    /// chapter, and turn numbering on.
    #[tokio::test]
    async fn copies_keep_exercise_numbering_off() {
        insert_data!(:tx, :user, :org, :course);
        sqlx::query("UPDATE courses SET exercise_numbering = 'off' WHERE id = $1")
            .bind(course)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "en-GB".into()),
            true,
            user,
        )
        .await
        .unwrap();
        assert_eq!(copy.exercise_numbering, ExerciseNumbering::Off);

        let target_clg =
            course_language_groups::insert(tx.as_mut(), PKeyPolicy::Generate, "numbering-clg")
                .await
                .unwrap();
        let language_version = copy_course_with_language_group(
            tx.as_mut(),
            course,
            target_clg,
            &{
                let mut new_course = create_new_course(org, "sv-SE".into());
                new_course.slug = "numbering-language-version".into();
                new_course
            },
            user,
        )
        .await
        .unwrap();
        assert_eq!(language_version.exercise_numbering, ExerciseNumbering::Off);
    }

    #[tokio::test]
    async fn copies_course_instances() {
        insert_data!(:tx, :user, :org, :course, instance: _instance);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "en-GB".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let copied_instances =
            crate::course_instances::get_course_instances_for_course(tx.as_mut(), copied_course.id)
                .await
                .unwrap();
        assert_eq!(copied_instances.len(), 1);
    }

    #[tokio::test]
    async fn copies_course_modules() {
        insert_data!(:tx, :user, :org, :course);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "pt-BR".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();

        let original_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course.id)
            .await
            .unwrap();
        let copied_modules = crate::course_modules::get_by_course_id(tx.as_mut(), copied_course.id)
            .await
            .unwrap();
        assert_eq!(
            original_modules.first().unwrap().id,
            copied_modules.first().unwrap().copied_from.unwrap(),
        )
    }

    async fn insert_certificate_configuration(conn: &mut PgConnection) -> Uuid {
        let background_svg_file_upload_id = crate::file_uploads::insert(
            &mut *conn,
            "background.svg",
            "certificates/background.svg",
            "image/svg+xml",
            None,
            None,
        )
        .await
        .unwrap();
        let configuration = crate::certificate_configurations::DatabaseCertificateConfiguration {
            id: Uuid::new_v4(),
            certificate_owner_name_y_pos: None,
            certificate_owner_name_x_pos: None,
            certificate_owner_name_font_size: None,
            certificate_owner_name_text_color: None,
            certificate_owner_name_text_anchor: None,
            certificate_validate_url_y_pos: None,
            certificate_validate_url_x_pos: None,
            certificate_validate_url_font_size: None,
            certificate_validate_url_text_color: None,
            certificate_validate_url_text_anchor: None,
            certificate_date_y_pos: None,
            certificate_date_x_pos: None,
            certificate_date_font_size: None,
            certificate_date_text_color: None,
            certificate_date_text_anchor: None,
            certificate_locale: None,
            paper_size: None,
            background_svg_path: "certificates/background.svg".to_string(),
            background_svg_file_upload_id,
            overlay_svg_path: None,
            overlay_svg_file_upload_id: None,
            render_certificate_grade: false,
            certificate_grade_y_pos: None,
            certificate_grade_x_pos: None,
            certificate_grade_font_size: None,
            certificate_grade_text_color: None,
            certificate_grade_text_anchor: None,
        };
        crate::certificate_configurations::insert(conn, &configuration)
            .await
            .unwrap()
            .id
    }

    async fn certificate_configurations_for_course(
        conn: &mut PgConnection,
        course_id: Uuid,
    ) -> Vec<crate::certificate_configurations::CertificateConfigurationAndRequirements> {
        crate::certificate_configurations::get_default_certificate_configurations_and_requirements_by_course(
            conn, course_id,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn copies_certificate_configurations() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let configuration = insert_certificate_configuration(tx.as_mut()).await;
        crate::certificate_configuration_to_requirements::insert(
            tx.as_mut(),
            configuration,
            Some(course_module.id),
        )
        .await
        .unwrap();

        let new_course = create_new_course(org, "en-NZ".into());
        let copied_course = copy_course(tx.as_mut(), course, &new_course, true, user)
            .await
            .unwrap();

        let copied = certificate_configurations_for_course(tx.as_mut(), copied_course.id).await;
        assert_eq!(copied.len(), 1);
        let required_module_id = *copied[0]
            .requirements
            .course_module_ids
            .first()
            .expect("the copied configuration should require a module");
        let required_module = crate::course_modules::get_by_id(tx.as_mut(), required_module_id)
            .await
            .unwrap();
        assert_eq!(required_module.course_id, copied_course.id);
        assert_eq!(required_module.copied_from, Some(course_module.id));
    }

    /// Older data can hold requirements pointing at a deleted configuration.
    #[tokio::test]
    async fn skips_requirements_of_deleted_certificate_configurations() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let configuration = insert_certificate_configuration(tx.as_mut()).await;
        crate::certificate_configurations::delete(tx.as_mut(), configuration)
            .await
            .unwrap();
        // `delete` clears requirements, so the link has to come after it.
        crate::certificate_configuration_to_requirements::insert(
            tx.as_mut(),
            configuration,
            Some(course_module.id),
        )
        .await
        .unwrap();

        let new_course = create_new_course(org, "en-IE".into());
        let copied_course = copy_course(tx.as_mut(), course, &new_course, true, user)
            .await
            .unwrap();

        assert!(
            certificate_configurations_for_course(tx.as_mut(), copied_course.id)
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn copies_course_chapters() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, :chapter);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "sv-SV".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let copied_chapters = crate::chapters::get_course_chapters(tx.as_mut(), copied_course.id)
            .await
            .unwrap();
        assert_eq!(copied_chapters.len(), 1);
        assert_eq!(copied_chapters.first().unwrap().copied_from, Some(chapter));
    }

    #[tokio::test]
    async fn updates_chapter_front_pages() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, chapter: _chapter);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "fr-CA".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let copied_chapters = crate::chapters::get_course_chapters(tx.as_mut(), copied_course.id)
            .await
            .unwrap();
        let copied_chapter = copied_chapters.first().unwrap();
        let copied_chapter_front_page =
            crate::pages::get_page(tx.as_mut(), copied_chapter.front_page_id.unwrap())
                .await
                .unwrap();
        assert_eq!(copied_chapter_front_page.course_id, Some(copied_course.id));
    }

    #[tokio::test]
    async fn copies_course_pages() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, :chapter, page: _page);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "es-US".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let mut original_pages_by_id: HashMap<Uuid, Page> =
            crate::pages::get_all_by_course_id_and_visibility(
                tx.as_mut(),
                course.id,
                crate::pages::PageVisibility::Any,
            )
            .await
            .unwrap()
            .into_iter()
            .map(|page| (page.id, page))
            .collect();
        assert_eq!(original_pages_by_id.len(), 3);
        let copied_pages = crate::pages::get_all_by_course_id_and_visibility(
            tx.as_mut(),
            copied_course.id,
            crate::pages::PageVisibility::Any,
        )
        .await
        .unwrap();
        assert_eq!(copied_pages.len(), 3);
        copied_pages.into_iter().for_each(|copied_page| {
            assert!(
                original_pages_by_id
                    .remove(&copied_page.copied_from.unwrap())
                    .is_some()
            );
        });
        assert!(original_pages_by_id.is_empty());
    }

    #[tokio::test]
    async fn updates_course_slugs_in_internal_links_in_pages_contents() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, :chapter, :page);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        crate::pages::update_page_content(
            tx.as_mut(),
            page,
            &serde_json::json!([{
                "name": "core/paragraph",
                "isValid": true,
                "clientId": "b2ecb473-38cc-4df1-84f7-45709cc63e95",
                "attributes": {
                    "content": format!("Internal link <a href=\"http://project-331.local/org/uh-cs/courses/{slug2}\">http://project-331.local/org/uh-cs/courses/{slug1}</a>", slug2 = course.slug, slug1 = course.slug),
                    "dropCap":false
                },
                "innerBlocks": []
            }]),
        )
        .await.unwrap();

        let new_course = create_new_course(org, "fi-FI".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();

        let copied_pages = crate::pages::get_all_by_course_id_and_visibility(
            tx.as_mut(),
            copied_course.id,
            crate::pages::PageVisibility::Any,
        )
        .await
        .unwrap();
        let copied_page = copied_pages
            .into_iter()
            .find(|copied_page| copied_page.copied_from == Some(page))
            .unwrap();
        let copied_content_in_page = copied_page.content[0]["attributes"]["content"]
            .as_str()
            .unwrap();
        let content_with_updated_course_slug = format!(
            "Internal link <a href=\"http://project-331.local/org/uh-cs/courses/copied-course\">http://project-331.local/org/uh-cs/courses/{}</a>",
            course.slug
        );
        assert_eq!(copied_content_in_page, content_with_updated_course_slug);
    }

    #[tokio::test]
    async fn updates_exercise_id_in_content() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, :chapter, :page, :exercise);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        crate::pages::update_page_content(
            tx.as_mut(),
            page,
            &serde_json::json!([{
                "name": "moocfi/exercise",
                "isValid": true,
                "clientId": "b2ecb473-38cc-4df1-84f7-06709cc63e95",
                "attributes": {
                    "id": exercise,
                    "name": "Exercise"
                },
                "innerBlocks": []
            }]),
        )
        .await
        .unwrap();
        let new_course = create_new_course(org, "es-MX".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let copied_pages = crate::pages::get_all_by_course_id_and_visibility(
            tx.as_mut(),
            copied_course.id,
            crate::pages::PageVisibility::Any,
        )
        .await
        .unwrap();
        let copied_page = copied_pages
            .into_iter()
            .find(|copied_page| copied_page.copied_from == Some(page))
            .unwrap();
        let copied_exercise_id_in_content =
            Uuid::parse_str(copied_page.content[0]["attributes"]["id"].as_str().unwrap()).unwrap();
        let copied_exercise =
            crate::exercises::get_by_id(tx.as_mut(), copied_exercise_id_in_content)
                .await
                .unwrap();
        assert_eq!(copied_exercise.course_id.unwrap(), copied_course.id);
    }

    #[tokio::test]
    async fn copies_exercises_tasks_and_slides() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _course_module, :chapter, :page, :exercise, :slide, :task);
        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let new_course = create_new_course(org, "fi-SV".into());
        let copied_course = copy_course(tx.as_mut(), course.id, &new_course, true, user)
            .await
            .unwrap();
        let copied_exercises =
            crate::exercises::get_exercises_by_course_id(tx.as_mut(), copied_course.id)
                .await
                .unwrap();
        assert_eq!(copied_exercises.len(), 1);
        let copied_exercise = copied_exercises.first().unwrap();
        assert_eq!(copied_exercise.copied_from, Some(exercise));
        let original_exercise = crate::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        assert_eq!(
            copied_exercise.max_tries_per_slide,
            original_exercise.max_tries_per_slide
        );
        assert_eq!(
            copied_exercise.limit_number_of_tries,
            original_exercise.limit_number_of_tries
        );
        assert_eq!(
            copied_exercise.needs_peer_review,
            original_exercise.needs_peer_review
        );
        assert_eq!(
            copied_exercise.use_course_default_peer_or_self_review_config,
            original_exercise.use_course_default_peer_or_self_review_config
        );
        let copied_slides = crate::exercise_slides::get_exercise_slides_by_exercise_id(
            tx.as_mut(),
            copied_exercise.id,
        )
        .await
        .unwrap();
        assert_eq!(copied_slides.len(), 1);
        let copied_slide = copied_slides.first().unwrap();
        let copied_tasks: Vec<ExerciseTask> =
            crate::exercise_tasks::get_exercise_tasks_by_exercise_slide_id(
                tx.as_mut(),
                &copied_slide.id,
            )
            .await
            .unwrap();
        assert_eq!(copied_tasks.len(), 1);
        let copied_task = copied_tasks.first().unwrap();
        assert_eq!(copied_task.copied_from, Some(task));

        let original_course_chapters = crate::chapters::get_course_chapters(tx.as_mut(), course.id)
            .await
            .unwrap();
        for original_chapter in original_course_chapters {
            for copied_exercise in &copied_exercises {
                assert_ne!(original_chapter.id, copied_exercise.id);
            }
        }
    }

    #[tokio::test]
    async fn copies_repositories_with_their_exercises_and_points_tasks_at_the_copies() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m,
                     :chapter, :page, :exercise, :slide, task: task);
        let repository_id = Uuid::new_v4();
        crate::exercise_repositories::new(
            tx.as_mut(),
            repository_id,
            CourseOrExamId::Course(course),
            "https://example.com/repo.git",
            Some("main"),
            None,
            None,
        )
        .await
        .unwrap();
        let exercise_id = Uuid::new_v4();
        crate::repository_exercises::insert(
            tx.as_mut(),
            exercise_id,
            repository_id,
            &crate::repository_exercises::RepositoryExerciseVersion {
                part: "part01",
                name: "ex",
                checksum: &[1, 2],
                archive_path: "repository_exercises/a/b-c.tar.zst",
                download_url: "http://example.com/api/v0/files/repository_exercises/a/b-c.tar.zst",
                details: &serde_json::json!({ "plugin": "python3" }),
            },
        )
        .await
        .unwrap();
        let picked = crate::repository_exercises::get_for_repository(tx.as_mut(), repository_id)
            .await
            .unwrap()
            .remove(0);
        sqlx::query("UPDATE exercise_tasks SET repository_exercise_id = $2 WHERE id = $1")
            .bind(task)
            .bind(picked.id)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();

        let new_course = create_new_course(org, "fi-SV".into());
        let copied_course = copy_course(tx.as_mut(), course, &new_course, true, user)
            .await
            .unwrap();

        let copied_repositories = crate::exercise_repositories::get_for_course_or_exam(
            tx.as_mut(),
            CourseOrExamId::Course(copied_course.id),
        )
        .await
        .unwrap();
        assert_eq!(copied_repositories.len(), 1);
        assert_eq!(copied_repositories[0].branch.as_deref(), Some("main"));
        assert_eq!(copied_repositories[0].exercise_task_count, 1);
        let copied_exercises = crate::repository_exercises::get_for_course_or_exam(
            tx.as_mut(),
            CourseOrExamId::Course(copied_course.id),
        )
        .await
        .unwrap();
        assert_eq!(copied_exercises.len(), 1);
        let copied_exercise = &copied_exercises[0];
        assert_ne!(copied_exercise.id, picked.id);
        assert_eq!(copied_exercise.download_url, picked.download_url);

        let copied_task_exercise: Option<Uuid> = sqlx::query_scalar(
            "SELECT repository_exercise_id FROM exercise_tasks WHERE copied_from = $1",
        )
        .bind(task)
        .fetch_one(&mut **tx.as_mut())
        .await
        .unwrap();
        assert_eq!(copied_task_exercise, Some(copied_exercise.id));
    }

    /// A copied course's specs name the same stored files as the originals, so the copy has to
    /// declare them too. Without this the file is declared only by the original task, and editing
    /// or deleting the original hands the copy's files to the abandoned-upload reaper.
    #[tokio::test]
    async fn copies_the_files_the_specs_declare() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m,
                     :chapter, :page, :exercise, :slide, task: task);
        let file_upload_id = crate::file_uploads::insert(
            tx.as_mut(),
            "teacher-example.pdf",
            "declaring-service/teacher-example.pdf",
            "application/pdf",
            None,
            None,
        )
        .await
        .unwrap();
        crate::exercise_task_spec_files::replace_for_exercise_task(
            tx.as_mut(),
            task,
            crate::exercise_task_spec_files::SpecKind::Private,
            &[file_upload_id],
        )
        .await
        .unwrap();

        let new_meta = create_new_course(org, "fi-FI".into());
        let copied_course = copy_course(tx.as_mut(), course, &new_meta, false, user)
            .await
            .unwrap();

        let copied_exercise =
            crate::exercises::get_exercises_by_course_id(tx.as_mut(), copied_course.id)
                .await
                .unwrap()
                .pop()
                .unwrap();
        let copied_slides = crate::exercise_slides::get_exercise_slides_by_exercise_ids(
            tx.as_mut(),
            &[copied_exercise.id],
        )
        .await
        .unwrap();
        let copied_tasks = crate::exercise_tasks::get_exercise_tasks_by_exercise_slide_ids(
            tx.as_mut(),
            &copied_slides
                .iter()
                .map(|slide| slide.id)
                .collect::<Vec<_>>(),
        )
        .await
        .unwrap();
        let copied_task = copied_tasks.first().expect("the copy has a task");

        let declared = crate::exercise_task_spec_files::get_for_exercise_task(
            tx.as_mut(),
            copied_task.id,
            crate::exercise_task_spec_files::SpecKind::Private,
        )
        .await
        .unwrap();
        assert_eq!(declared, vec![file_upload_id]);
    }

    /// A column missing from a copy's column list would silently give the copy the default, so
    /// every optional field of the source is set.
    #[tokio::test]
    async fn copies_lti_exercises_with_their_links_and_specs() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m,
                     :chapter, :page, exercise: plain_exercise, slide: _s, task: _t);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let place = (course, chapter, page);
        let scored = insert_lti_exercise(tx.as_mut(), place, "scored", tool).await;
        let other = insert_lti_exercise(tx.as_mut(), place, "other", tool).await;
        lti_tool_resource_links::update_settings(
            tx.as_mut(),
            scored.link,
            &LtiToolResourceLinkSettings {
                title: "scored".to_string(),
                description: Some("About".to_string()),
                target_link_uri: Some("https://tool.example.com/one".to_string()),
                custom_parameters: [("level".to_string(), "2".to_string())].into(),
                opens_in_new_window: true,
            },
        )
        .await
        .unwrap();
        // The spec's id is not in canonical form, but still names the link.
        set_specs(
            tx.as_mut(),
            scored.task,
            &link_spec(&scored.link.to_string().to_uppercase()),
            &link_spec(&scored.link.to_string().to_uppercase()),
        )
        .await;
        lti_tool_resource_link_users::record(tx.as_mut(), scored.link, user)
            .await
            .unwrap();
        let source_before = lti_rows_of_course(tx.as_mut(), course).await;

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;

        assert_eq!(
            lti_rows_of_course(tx.as_mut(), course).await,
            source_before,
            "the source course is unchanged"
        );

        let exercises = crate::exercises::get_exercises_by_course_id(tx.as_mut(), copy)
            .await
            .unwrap();
        assert_eq!(exercises.len(), 3);
        for exercise in &exercises {
            assert_eq!(
                exercise.uses_lti_tool,
                exercise.id != copy_id(copy, plain_exercise)
            );
            let tasks =
                crate::exercise_tasks::get_exercise_tasks_by_exercise_id(tx.as_mut(), exercise.id)
                    .await
                    .unwrap();
            assert_eq!(tasks.len(), 1);
            assert_eq!(tasks[0].exercise_type == "lti-tool", exercise.uses_lti_tool);
        }

        for source in [&scored, &other] {
            let source_link = lti_tool_resource_links::get_by_id(tx.as_mut(), source.link)
                .await
                .unwrap();
            let link = lti_tool_resource_links::get_by_exercise(
                tx.as_mut(),
                copy_id(copy, source.exercise),
            )
            .await
            .unwrap()
            .expect("the copied exercise has a link");
            assert_eq!(
                link,
                LtiToolResourceLink {
                    id: copy_id(copy, source.link),
                    course_id: copy,
                    exercise_id: Some(copy_id(copy, source.exercise)),
                    created_at: link.created_at,
                    updated_at: link.updated_at,
                    ..source_link
                }
            );
            assert_eq!(
                specs(tx.as_mut(), copy_id(copy, source.task)).await,
                (
                    link_spec(&link.id.to_string()),
                    link_spec(&link.id.to_string())
                )
            );
            assert!(
                !lti_tool_resource_link_users::has_launched(tx.as_mut(), link.id, user)
                    .await
                    .unwrap()
            );
        }
        assert_eq!(
            lti_tool_resource_links::get_by_course(tx.as_mut(), copy)
                .await
                .unwrap()
                .len(),
            2
        );

        let copied_rows = lti_rows_of_course(tx.as_mut(), copy).await.to_string();
        for source in [&scored, &other] {
            for id in [source.exercise, source.link, course] {
                assert!(
                    !copied_rows.contains(&id.to_string()),
                    "the copy names a row of the source course"
                );
            }
        }

        let history =
            crate::page_history::history(tx.as_mut(), copy_id(copy, page), Pagination::default())
                .await
                .unwrap();
        assert_eq!(history.len(), 1);
        let history = history[0].content.to_string();
        assert!(history.contains(&copy_id(copy, scored.link).to_string()));
        assert!(!history.to_lowercase().contains(&scored.link.to_string()));
    }

    #[tokio::test]
    async fn copies_an_lti_exercise_whose_tool_is_not_available_in_the_copy() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let source = insert_lti_exercise(tx.as_mut(), (course, chapter, page), "e", tool).await;

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;

        let exercise = crate::exercises::get_by_id(tx.as_mut(), copy_id(copy, source.exercise))
            .await
            .unwrap();
        assert!(exercise.uses_lti_tool);
        let link = lti_tool_resource_links::get_by_exercise(tx.as_mut(), exercise.id)
            .await
            .unwrap()
            .expect("the link is copied");
        assert_eq!(link.lti_tool_registration_id, tool);
    }

    #[tokio::test]
    async fn the_link_of_a_paused_lti_tool_is_copied_too() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let source = insert_lti_exercise(tx.as_mut(), (course, chapter, page), "e", tool).await;
        lti_tool_registrations::set_state(tx.as_mut(), tool, LtiRegistrationState::Inactive)
            .await
            .unwrap();

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;

        let link = lti_tool_resource_links::get_by_id(tx.as_mut(), copy_id(copy, source.link))
            .await
            .unwrap();
        let history = lti_tool_resource_links::get_link_copy_history(tx.as_mut(), link.id)
            .await
            .unwrap();
        assert_eq!(history, [source.link]);
    }

    /// The copy of a removed tool's exercise is also without its tool. Links that belong to no
    /// copied exercise stay behind.
    #[tokio::test]
    async fn copies_only_the_live_lti_links_of_copied_exercises() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let place = (course, chapter, page);
        let removed_tool = insert_lti_exercise(tx.as_mut(), place, "removed tool", tool).await;
        lti_tool_resource_links::delete(tx.as_mut(), removed_tool.link)
            .await
            .unwrap();
        let deleted_exercise = insert_lti_exercise(tx.as_mut(), place, "deleted", tool).await;
        crate::exercises::edit_for_testing(tx.as_mut(), deleted_exercise.exercise, |it| {
            it.deleted_at = Some(Utc::now());
        })
        .await
        .unwrap();
        insert_link(tx.as_mut(), course, None, tool).await;

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;

        assert_eq!(
            lti_tool_resource_links::get_by_course(tx.as_mut(), copy)
                .await
                .unwrap(),
            vec![]
        );
        let exercise =
            crate::exercises::get_by_id(tx.as_mut(), copy_id(copy, removed_tool.exercise))
                .await
                .unwrap();
        assert!(exercise.uses_lti_tool);
        let spec = link_spec(&copy_id(copy, removed_tool.link).to_string());
        assert_eq!(
            specs(tx.as_mut(), copy_id(copy, removed_tool.task)).await,
            (spec.clone(), spec)
        );
    }

    #[tokio::test]
    async fn copies_the_lti_links_of_pages_and_points_their_blocks_at_the_copies() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let in_block = insert_placed_link(tx.as_mut(), course, LtiToolPlacement::Block, tool).await;
        let on_course =
            insert_placed_link(tx.as_mut(), course, LtiToolPlacement::CourseLink, tool).await;
        let deleted = insert_placed_link(tx.as_mut(), course, LtiToolPlacement::Block, tool).await;
        lti_tool_resource_links::delete(tx.as_mut(), deleted)
            .await
            .unwrap();
        lti_tool_resource_link_users::record(tx.as_mut(), in_block, user)
            .await
            .unwrap();
        let tool_block = |link: Option<Uuid>| {
            serde_json::json!({
                "name": "moocfi/lti-tool",
                "isValid": true,
                "clientId": "b2ecb473-38cc-4df1-84f7-06709cc63e95",
                "attributes": link.map_or(serde_json::json!({}), |id| {
                    serde_json::json!({ "resourceLinkId": id })
                }),
                "innerBlocks": [],
            })
        };
        let group = |inner: Value| {
            serde_json::json!({
                "name": "core/group",
                "isValid": true,
                "clientId": "b2ecb473-38cc-4df1-84f7-06709cc63e96",
                "attributes": {},
                "innerBlocks": [inner],
            })
        };
        let source = Value::Array(vec![
            tool_block(Some(in_block)),
            tool_block(Some(deleted)),
            tool_block(None),
            group(tool_block(Some(on_course))),
        ]);
        crate::pages::update_page_content(tx.as_mut(), page, &source)
            .await
            .unwrap();

        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;

        let mut copied = lti_tool_resource_links::get_by_course(tx.as_mut(), copy)
            .await
            .unwrap()
            .into_iter()
            .map(|link| (link.id, link.placement))
            .collect::<Vec<_>>();
        copied.sort_by_key(|(id, _)| *id != copy_id(copy, in_block));
        assert_eq!(
            copied,
            [
                (copy_id(copy, in_block), LtiToolPlacement::Block,),
                (copy_id(copy, on_course), LtiToolPlacement::CourseLink,),
            ]
        );
        assert!(
            !lti_tool_resource_link_users::has_launched(tx.as_mut(), copy_id(copy, in_block), user)
                .await
                .unwrap()
        );
        let copied_page = crate::pages::get_page(tx.as_mut(), copy_id(copy, page))
            .await
            .unwrap();
        // The block of the deleted link is left out, and the one without a tool stays.
        assert_eq!(
            copied_page.content,
            Value::Array(vec![
                tool_block(Some(copy_id(copy, in_block))),
                tool_block(None),
                group(tool_block(Some(copy_id(copy, on_course)))),
            ])
        );
    }

    #[tokio::test]
    async fn a_malformed_lti_task_stops_the_whole_copy() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let place = (course, chapter, page);
        let broken = insert_lti_exercise(tx.as_mut(), place, "Broken exercise", tool).await;
        let valid = link_spec(&broken.link.to_string());
        for malformed in [
            Value::Null,
            serde_json::json!({}),
            serde_json::json!([broken.link]),
            serde_json::json!({ "lti_tool_resource_link_id": null }),
            serde_json::json!({ "lti_tool_resource_link_id": 1 }),
            link_spec("not-a-uuid"),
        ] {
            for (private_spec, public_spec) in [(&malformed, &valid), (&valid, &malformed)] {
                set_specs(tx.as_mut(), broken.task, private_spec, public_spec).await;
                let new_course = create_new_course(org, "fi-FI".into());
                copy_course(tx.as_mut(), course, &new_course, false, user)
                    .await
                    .expect_err("the copy fails");
            }
        }

        let courses = crate::courses::get_by_organization_id(tx.as_mut(), org)
            .await
            .unwrap();
        assert!(courses.iter().all(|it| it.copied_from.is_none()));
    }

    #[tokio::test]
    async fn a_copied_lti_page_saves_without_changes() {
        insert_data!(:tx, :user, :org, :course, instance: _i, course_module: _m, :chapter, :page);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        // Not deployed for the copy, which must not stop the save.
        let source = insert_lti_exercise(tx.as_mut(), (course, chapter, page), "e", tool).await;
        let copy = copy_course(
            tx.as_mut(),
            course,
            &create_new_course(org, "fi-FI".into()),
            false,
            user,
        )
        .await
        .unwrap()
        .id;
        let before = lti_rows_of_course(tx.as_mut(), copy).await;
        let copied_page = pages::get_page_with_exercises(tx.as_mut(), copy_id(copy, page))
            .await
            .unwrap();

        pages::update_page(
            tx.as_mut(),
            pages::PageUpdateArgs {
                page_id: copied_page.page.id,
                author: crate::entity_history::HistoryAuthor::user(user),
                cms_page_update: pages::CmsPageUpdate {
                    content: copied_page.page.blocks_cloned().unwrap(),
                    exercises: copied_page.exercises,
                    exercise_slides: copied_page.exercise_slides,
                    exercise_tasks: copied_page.exercise_tasks,
                    url_path: copied_page.page.url_path,
                    title: copied_page.page.title,
                    chapter_id: copied_page.page.chapter_id,
                    hidden: copied_page.page.hidden,
                },
                retain_ids: false,
                history_change_reason: HistoryChangeReason::PageSaved,
                is_exam_page: false,
            },
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();

        assert_eq!(lti_rows_of_course(tx.as_mut(), copy).await, before);
        let exercise = crate::exercises::get_by_id(tx.as_mut(), copy_id(copy, source.exercise))
            .await
            .unwrap();
        assert!(exercise.uses_lti_tool);
    }

    struct LtiExercise {
        exercise: Uuid,
        task: Uuid,
        link: Uuid,
    }

    /// An LTI exercise as a page save leaves it, in the course, chapter and page of `place`.
    async fn insert_lti_exercise(
        conn: &mut PgConnection,
        (course, chapter, page): (Uuid, Uuid, Uuid),
        name: &str,
        tool: Uuid,
    ) -> LtiExercise {
        let exercise =
            crate::exercises::insert(conn, PKeyPolicy::Generate, course, name, page, chapter, 1)
                .await
                .unwrap();
        use_lti_tool_in_exercise(conn, exercise).await;
        let link = insert_link(conn, course, Some(exercise), tool).await;
        let slide = crate::exercise_slides::insert(conn, PKeyPolicy::Generate, exercise, 0)
            .await
            .unwrap();
        let spec = link_spec(&link.to_string());
        let task = crate::exercise_tasks::insert(
            conn,
            PKeyPolicy::Generate,
            crate::exercise_tasks::NewExerciseTask {
                exercise_slide_id: slide,
                exercise_type: "lti-tool".to_string(),
                assignment: vec![],
                public_spec: Some(spec.clone()),
                private_spec: Some(spec),
                model_solution_spec: None,
                order_number: 0,
            },
        )
        .await
        .unwrap();
        LtiExercise {
            exercise,
            task,
            link,
        }
    }

    async fn insert_link(
        conn: &mut PgConnection,
        course_id: Uuid,
        exercise_id: Option<Uuid>,
        tool: Uuid,
    ) -> Uuid {
        insert_lti_tool_exercise_link(conn, tool, course_id, exercise_id)
            .await
            .id
    }

    async fn insert_placed_link(
        conn: &mut PgConnection,
        course_id: Uuid,
        placement: LtiToolPlacement,
        tool: Uuid,
    ) -> Uuid {
        lti_tool_resource_links::insert(
            conn,
            PKeyPolicy::Generate,
            &NewLtiToolResourceLink {
                lti_tool_registration_id: tool,
                course_id,
                placement,
                exercise_id: None,
                title: "Simulation".to_string(),
                description: None,
                target_link_uri: None,
                custom_parameters: Default::default(),
                opens_in_new_window: false,
            },
        )
        .await
        .unwrap()
        .id
    }

    fn copy_id(new_course_id: Uuid, source_id: Uuid) -> Uuid {
        Uuid::new_v5(&new_course_id, source_id.to_string().as_bytes())
    }

    fn link_spec(link_id: &str) -> Value {
        serde_json::json!({ "lti_tool_resource_link_id": link_id })
    }

    async fn set_specs(
        conn: &mut PgConnection,
        task: Uuid,
        private_spec: &Value,
        public_spec: &Value,
    ) {
        crate::exercise_tasks::edit_for_testing(conn, task, |it| {
            it.private_spec = Some(private_spec.clone());
            it.public_spec = Some(public_spec.clone());
        })
        .await
        .unwrap();
    }

    /// The task's private and public spec.
    async fn specs(conn: &mut PgConnection, task: Uuid) -> (Value, Value) {
        let task = crate::exercise_tasks::get_exercise_task_by_id(conn, task)
            .await
            .unwrap();
        (task.private_spec.unwrap(), task.public_spec.unwrap())
    }

    /// The course's links in full, and the specs of its LTI tasks.
    async fn lti_rows_of_course(conn: &mut PgConnection, course_id: Uuid) -> Value {
        let mut links = lti_tool_resource_links::get_by_course(conn, course_id)
            .await
            .unwrap();
        links.sort_by_key(|link| link.id);
        let mut specs = Vec::new();
        let exercises = crate::exercises::get_exercises_by_course_id(conn, course_id)
            .await
            .unwrap();
        for exercise in exercises {
            let tasks = crate::exercise_tasks::get_exercise_tasks_by_exercise_id(conn, exercise.id)
                .await
                .unwrap();
            specs.extend(
                tasks
                    .into_iter()
                    .filter(|task| task.exercise_type == "lti-tool")
                    .map(|task| {
                        (
                            task.id,
                            exercise.uses_lti_tool,
                            task.private_spec,
                            task.public_spec,
                        )
                    }),
            );
        }
        specs.sort_by_key(|(task_id, ..)| *task_id);
        serde_json::json!({ "links": links, "specs": specs })
    }

    fn create_new_course(organization_id: Uuid, language_code: String) -> NewCourse {
        NewCourse {
            name: "Copied course".to_string(),
            slug: "copied-course".to_string(),
            organization_id,
            language_code,
            teacher_in_charge_name: "Teacher".to_string(),
            teacher_in_charge_email: "teacher@example.com".to_string(),
            description: "".to_string(),
            is_draft: true,
            is_test_mode: false,
            is_unlisted: false,
            copy_user_permissions: false,
            is_joinable_by_code_only: false,
            join_code: None,
            ask_marketing_consent: false,
            flagged_answers_threshold: Some(3),
            can_add_chatbot: false,
        }
    }
}
