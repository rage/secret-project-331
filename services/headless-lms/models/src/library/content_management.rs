use futures::future::BoxFuture;
use headless_lms_utils::document_schema_processor::{
    COURSE_OBJECTIVE_PLACEHOLDERS, GutenbergBlock,
};
use url::Url;

use crate::{
    SpecFetcher,
    chapters::{self, DatabaseChapter, NewChapter},
    course_instances::{CourseInstance, NewCourseInstance},
    course_language_groups,
    course_modules::{CourseModule, NewCourseModule},
    courses::{self, Course, NewCourse},
    entity_history::{self, HistoryAuthor},
    exercise_service_info::ExerciseServiceInfoApi,
    library::entity_snapshots::ContentEntityType,
    pages::{self, NewPage, Page},
    peer_or_self_review_questions::CmsPeerOrSelfReviewQuestion,
    prelude::*,
};

#[derive(Debug, Clone)]
pub struct CreateNewCourseFixedIds {
    pub course_id: Uuid,
    pub default_course_instance_id: Uuid,
}

const FRONT_PAGE_TITLE_PLACEHOLDER: &str = "Welcome to...";
const FRONT_PAGE_SUBTITLE_PLACEHOLDER: &str = "Subheading";
const FRONT_PAGE_ABOUT_PLACEHOLDER: &str = "This course teaches you xxx.";

/// Text in the default page content that the teacher is meant to replace; a page still holding
/// one as a whole text attribute hasn't been written yet.
pub const TEMPLATE_PLACEHOLDER_TEXTS: [&str; 9] = [
    FRONT_PAGE_TITLE_PLACEHOLDER,
    FRONT_PAGE_SUBTITLE_PLACEHOLDER,
    FRONT_PAGE_ABOUT_PLACEHOLDER,
    COURSE_OBJECTIVE_PLACEHOLDERS[0].0,
    COURSE_OBJECTIVE_PLACEHOLDERS[0].1,
    COURSE_OBJECTIVE_PLACEHOLDERS[1].0,
    COURSE_OBJECTIVE_PLACEHOLDERS[1].1,
    COURSE_OBJECTIVE_PLACEHOLDERS[2].0,
    COURSE_OBJECTIVE_PLACEHOLDERS[2].1,
];

/// The content a new course's front page starts with.
pub fn default_course_front_page_content() -> Vec<GutenbergBlock> {
    vec![
        GutenbergBlock::landing_page_hero_section(
            FRONT_PAGE_TITLE_PLACEHOLDER,
            FRONT_PAGE_SUBTITLE_PLACEHOLDER,
        ),
        GutenbergBlock::landing_page_copy_text("About this course", FRONT_PAGE_ABOUT_PLACEHOLDER),
        GutenbergBlock::course_objective_section(),
        GutenbergBlock::empty_block_from_name("moocfi/course-chapter-grid".to_string()),
        GutenbergBlock::empty_block_from_name("moocfi/top-level-pages".to_string()),
        GutenbergBlock::empty_block_from_name("moocfi/congratulations".to_string()),
        GutenbergBlock::empty_block_from_name("moocfi/course-progress".to_string()),
    ]
}

/// Module credits of a new course's default module when none are given.
const DEFAULT_MODULE_ECTS_CREDITS: f32 = 5.0;

/// Overrides for what [`create_new_course_with_content`] starts a course with; `None` keeps the default.
#[derive(Debug, Clone, Default)]
pub struct NewCourseContent {
    pub front_page_content: Option<Vec<GutenbergBlock>>,
    pub default_module_ects_credits: Option<f32>,
}

/// Creates a new course with a front page and default instances.
pub async fn create_new_course(
    conn: &mut PgConnection,
    app_config: &ApplicationConfiguration,
    pkey_policy: PKeyPolicy<CreateNewCourseFixedIds>,
    new_course: NewCourse,
    user: Uuid,
    spec_fetcher: impl SpecFetcher,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
) -> ModelResult<(Course, Page, CourseInstance, CourseModule)> {
    create_new_course_with_content(
        conn,
        app_config,
        pkey_policy,
        new_course,
        user,
        NewCourseContent::default(),
        spec_fetcher,
        fetch_service_info,
    )
    .await
}

/// Like [`create_new_course`], with the given [`NewCourseContent`] overrides.
#[allow(clippy::too_many_arguments)]
pub async fn create_new_course_with_content(
    conn: &mut PgConnection,
    app_config: &ApplicationConfiguration,
    pkey_policy: PKeyPolicy<CreateNewCourseFixedIds>,
    new_course: NewCourse,
    user: Uuid,
    content: NewCourseContent,
    spec_fetcher: impl SpecFetcher,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
) -> ModelResult<(Course, Page, CourseInstance, CourseModule)> {
    let mut tx = conn.begin().await?;

    let course_language_group_id =
        course_language_groups::insert(&mut tx, PKeyPolicy::Generate, &new_course.slug).await?;

    let course_id = courses::insert(
        &mut tx,
        app_config,
        pkey_policy.map_ref(|x| x.course_id),
        course_language_group_id,
        &new_course,
    )
    .await?;
    let course = courses::get_course(&mut tx, course_id).await?;

    let course_front_page = NewPage {
        chapter_id: None,
        content: content
            .front_page_content
            .unwrap_or_else(default_course_front_page_content),
        course_id: Some(course.id),
        exam_id: None,
        front_page_of_chapter_id: None,
        title: course.name.clone(),
        url_path: String::from("/"),
        exercises: vec![],
        exercise_slides: vec![],
        exercise_tasks: vec![],
        content_search_language: None,
        hidden: false,
    };
    let page = crate::pages::insert_page(
        &mut tx,
        course_front_page,
        user,
        spec_fetcher,
        fetch_service_info,
    )
    .await?;

    // Create default course instance
    let default_course_instance = crate::course_instances::insert(
        &mut tx,
        pkey_policy.map_ref(|x| x.default_course_instance_id),
        NewCourseInstance {
            course_id: course.id,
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

    // Create default course module
    let default_module = crate::course_modules::insert(
        &mut tx,
        PKeyPolicy::Generate,
        &NewCourseModule::new_course_default(course.id).set_ects_credits(Some(
            content
                .default_module_ects_credits
                .unwrap_or(DEFAULT_MODULE_ECTS_CREDITS),
        )),
    )
    .await?;

    // Create course default peer review config
    let peer_or_self_review_config_id =
        crate::peer_or_self_review_configs::insert(&mut tx, PKeyPolicy::Generate, course.id, None)
            .await?;

    // Create peer review questions for default peer review config
    crate::peer_or_self_review_questions::upsert_multiple_peer_or_self_review_questions(
        &mut tx,
        &[
            CmsPeerOrSelfReviewQuestion {
                id: Uuid::new_v4(),
                peer_or_self_review_config_id,
                order_number: 0,
                question: "General comments".to_string(),
                question_type:
                    crate::peer_or_self_review_questions::PeerOrSelfReviewQuestionType::Essay,
                answer_required: false,
                weight: 0.0,
            },
            CmsPeerOrSelfReviewQuestion {
                id: Uuid::new_v4(),
                peer_or_self_review_config_id,
                order_number: 1,
                question: "The answer was correct".to_string(),
                question_type:
                    crate::peer_or_self_review_questions::PeerOrSelfReviewQuestionType::Scale,
                answer_required: true,
                weight: 0.0,
            },
            CmsPeerOrSelfReviewQuestion {
                id: Uuid::new_v4(),
                peer_or_self_review_config_id,
                order_number: 2,
                question: "The answer was easy to read".to_string(),
                question_type:
                    crate::peer_or_self_review_questions::PeerOrSelfReviewQuestionType::Scale,
                answer_required: true,
                weight: 0.0,
            },
        ],
    )
    .await?;

    tx.commit().await?;
    Ok((course, page, default_course_instance, default_module))
}

/// What a new chapter's front page starts as, whether a teacher or an agent creates the chapter.
pub struct ChapterFrontPage {
    pub title: String,
    pub url_path: String,
    pub content: Vec<GutenbergBlock>,
}

impl ChapterFrontPage {
    /// The front page of chapter `chapter_number`, titled `chapter_name`, with the standard blocks.
    pub fn new(chapter_name: &str, chapter_number: i32) -> Self {
        Self {
            title: chapter_name.to_string(),
            url_path: chapters::front_page_path(chapter_number),
            content: vec![
                GutenbergBlock::hero_section(chapter_name, ""),
                GutenbergBlock::empty_block_from_name("moocfi/pages-in-chapter".to_string()),
                GutenbergBlock::empty_block_from_name("moocfi/exercises-in-chapter".to_string()),
            ],
        }
    }
}

/// Creates a new chapter with a front page.
pub async fn create_new_chapter(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<(Uuid, Uuid)>,
    new_chapter: &NewChapter,
    user: Uuid,
    spec_fetcher: impl SpecFetcher,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
) -> ModelResult<(DatabaseChapter, Page)> {
    create_new_chapter_with_content(
        conn,
        pkey_policy,
        new_chapter,
        user,
        spec_fetcher,
        fetch_service_info,
        None,
    )
    .await
}

/// Creates a new chapter with a front page and optional custom content. Errors with
/// `ChapterUnlockRefused` if the chapter leaves the course with points requirements students could
/// not meet; see [`crate::library::chapter_unlocking::with_unlock_settings_change`].
pub async fn create_new_chapter_with_content(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<(Uuid, Uuid)>,
    new_chapter: &NewChapter,
    user: Uuid,
    spec_fetcher: impl SpecFetcher,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    custom_front_page_content: Option<Vec<GutenbergBlock>>,
) -> ModelResult<(DatabaseChapter, Page)> {
    let mut tx = conn.begin().await?;
    let created = crate::library::chapter_unlocking::with_unlock_settings_change(
        &mut tx,
        new_chapter.course_id,
        async move |conn: &mut PgConnection| {
            insert_chapter_with_front_page(
                conn,
                pkey_policy,
                new_chapter,
                user,
                spec_fetcher,
                fetch_service_info,
                custom_front_page_content,
            )
            .await
        },
    )
    .await?;
    tx.commit().await?;
    Ok(created)
}

async fn insert_chapter_with_front_page(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<(Uuid, Uuid)>,
    new_chapter: &NewChapter,
    user: Uuid,
    spec_fetcher: impl SpecFetcher,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    custom_front_page_content: Option<Vec<GutenbergBlock>>,
) -> ModelResult<(DatabaseChapter, Page)> {
    let chapter_id = chapters::insert(conn, pkey_policy.map_ref(|x| x.0), new_chapter).await?;
    let chapter = chapters::get_chapter(conn, chapter_id).await?;

    let front_page = ChapterFrontPage::new(&chapter.name, chapter.chapter_number);
    let chapter_frontpage = NewPage {
        chapter_id: Some(chapter.id),
        content: custom_front_page_content.unwrap_or(front_page.content),
        course_id: Some(chapter.course_id),
        exam_id: None,
        front_page_of_chapter_id: Some(chapter.id),
        title: front_page.title,
        url_path: front_page.url_path,
        exercises: vec![],
        exercise_slides: vec![],
        exercise_tasks: vec![],
        content_search_language: None,
        hidden: false,
    };

    let page = match pkey_policy {
        PKeyPolicy::Fixed((_, front_page_id)) => {
            let course = crate::courses::get_course(conn, chapter.course_id).await?;
            let page = pages::insert_page_row(
                conn,
                pages::PageRow {
                    id: PKeyPolicy::Fixed(front_page_id),
                    course: Some(&course),
                    exam_id: None,
                    chapter_id: Some(chapter.id),
                    url_path: &chapter_frontpage.url_path,
                    title: &chapter_frontpage.title,
                    order_number: 0,
                    hidden: chapter_frontpage.hidden,
                    content_search_language: None,
                    page_language_group_id: None,
                },
                &serde_json::to_value(&chapter_frontpage.content)?,
            )
            .await?;
            crate::page_history::insert(
                conn,
                PKeyPolicy::Generate,
                page.id,
                page.title.as_str(),
                &crate::page_history::PageHistoryContent {
                    content: page.content.clone(),
                    exercises: chapter_frontpage.exercises,
                    exercise_slides: chapter_frontpage.exercise_slides,
                    exercise_tasks: chapter_frontpage.exercise_tasks,
                    peer_or_self_review_configs: vec![],
                    peer_or_self_review_questions: vec![],
                },
                crate::page_history::HistoryChangeReason::PageSaved,
                HistoryAuthor::user(user),
                None,
            )
            .await?;
            page
        }
        PKeyPolicy::Generate => {
            pages::insert_page_unchecked(
                conn,
                chapter_frontpage,
                user,
                spec_fetcher,
                fetch_service_info,
            )
            .await?
        }
    };

    sqlx::query!(
        "UPDATE chapters SET front_page_id = $1 WHERE id = $2",
        page.id,
        chapter.id
    )
    .execute(&mut *conn)
    .await?;

    let updated_chapter = chapters::get_chapter(conn, chapter.id).await?;
    entity_history::record_current(
        conn,
        ContentEntityType::Chapter,
        chapter.id,
        HistoryAuthor::user(user),
    )
    .await?;
    Ok((updated_chapter, page))
}
