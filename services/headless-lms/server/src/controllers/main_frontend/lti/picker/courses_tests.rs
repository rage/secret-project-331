use actix_web::ResponseError;
use actix_web::http::StatusCode;
use headless_lms_lti::LtiTarget;
use headless_lms_lti::score_sources::{LearnerScore, ScoreOutcome, ScoreSource, TargetScoreSource};
use headless_lms_models::test_helper::insert_lti_platform_registration;
use models::course_instance_enrollments::{self, NewCourseInstanceEnrollment};
use models::course_module_completions::{
    self, CourseModuleCompletionGranter, NewCourseModuleCompletion,
};
use models::courses::NewCourse;
use models::exercises::{ActivityProgress, GradingProgress};
use models::lti::lti_course_publications::LtiReportMode;
use models::roles::{self, RoleDomain, UserRole};
use models::user_exercise_states::UserExerciseStateUpdate;

use super::*;
use crate::domain::authorization::fetch_user_roles;
use crate::test_helper::*;

/// An English course and its Finnish version, published to the platform of `context`.
pub struct Fixture {
    pub context: PickerContext,
    pub english: Uuid,
    pub finnish: Uuid,
    pub group: Uuid,
    pub chapter: Uuid,
    pub front_page: Uuid,
    /// Not a front page. The exercise of `exercise_group` is on it.
    pub page: Uuid,
    pub exercise_group: Uuid,
}

macro_rules! fixture {
    ($tx:ident, $fixture:ident) => {
        insert_data!(:tx, user: author, :org, :course, instance: _instance, :course_module, :chapter, page: front_page, exercise: _exercise);
        let mut $tx = tx;
        #[allow(unused_mut)]
        let mut $fixture =
            Fixture::new($tx.as_mut(), author, org, [course, chapter, front_page]).await;
    };
}

impl Fixture {
    pub async fn new(
        conn: &mut PgConnection,
        author: Uuid,
        org: Uuid,
        [english, chapter, front_page]: [Uuid; 3],
    ) -> Self {
        let (page, exercise) =
            insert_ordinary_page(conn, author, english, chapter, "/chapter-1/ordinary").await;
        let finnish = models::library::copying::copy_course(
            conn,
            english,
            &NewCourse {
                name: "Kurssi".to_string(),
                slug: Uuid::new_v4().to_string(),
                organization_id: org,
                language_code: "fi".to_string(),
                teacher_in_charge_name: "Teacher".to_string(),
                teacher_in_charge_email: "teacher@example.com".to_string(),
                description: "Description".to_string(),
                is_draft: false,
                is_test_mode: false,
                is_unlisted: false,
                copy_user_permissions: false,
                is_joinable_by_code_only: false,
                join_code: None,
                ask_marketing_consent: false,
                flagged_answers_threshold: None,
                can_add_chatbot: false,
            },
            true,
            author,
        )
        .await
        .unwrap();
        let exercise_group = models::exercises::get_by_id(conn, exercise)
            .await
            .unwrap()
            .exercise_language_group_id
            .unwrap();
        let registration = insert_lti_platform_registration(conn).await;
        let group = finnish.course_language_group_id;
        lti_course_publications::publish(conn, group, registration.id, true)
            .await
            .unwrap();
        // Courses made in one transaction are equally old.
        models::courses::edit_for_testing(conn, finnish.id, |it| {
            it.created_at += chrono::Duration::hours(1);
        })
        .await
        .unwrap();
        Self {
            context: PickerContext {
                user_id: author,
                roles: vec![],
                registration,
            },
            english,
            finnish: finnish.id,
            group,
            chapter,
            front_page,
            page,
            exercise_group,
        }
    }

    pub async fn allow(&mut self, conn: &mut PgConnection, role: UserRole, course_id: Uuid) {
        let user_id = self.context.user_id;
        roles::insert(conn, user_id, role, RoleDomain::Course(course_id))
            .await
            .unwrap();
        self.context.roles = fetch_user_roles(conn, Some(user_id)).await.unwrap();
    }

    fn targets(&self) -> [LtiTarget; 3] {
        [
            LtiTarget::Content(CourseContent::Course {
                language_group: self.group,
            }),
            LtiTarget::Content(CourseContent::Page(self.page)),
            LtiTarget::Content(CourseContent::Exercise {
                exercise_language_group: self.exercise_group,
            }),
        ]
    }

    /// The maximum of the item when it is picked in the version.
    async fn maximum(
        &self,
        conn: &mut PgConnection,
        target: LtiTarget,
        course_id: Uuid,
    ) -> Option<f64> {
        pick(conn, &self.context, target, Some(course_id))
            .await
            .unwrap()
            .score_maximum
    }

    async fn refusal(&self, conn: &mut PgConnection, target: LtiTarget) -> StatusCode {
        let refused = pick(conn, &self.context, target, None).await;
        refused.unwrap_err().status_code()
    }
}

/// Adds a page that is not a front page, and an exercise on it, to the chapter.
async fn insert_ordinary_page(
    conn: &mut PgConnection,
    author: Uuid,
    course: Uuid,
    chapter: Uuid,
    url_path: &str,
) -> (Uuid, Uuid) {
    let new_page = models::pages::NewPage {
        exercises: vec![],
        exercise_slides: vec![],
        exercise_tasks: vec![],
        content: vec![],
        url_path: url_path.to_string(),
        title: "Ordinary page".to_string(),
        course_id: Some(course),
        exam_id: None,
        chapter_id: Some(chapter),
        front_page_of_chapter_id: None,
        content_search_language: None,
        hidden: false,
    };
    let page = models::pages::insert_page(
        conn,
        new_page,
        author,
        |_, _, _, _| unimplemented!(),
        |_| unimplemented!(),
    )
    .await
    .unwrap()
    .id;
    let exercise = models::exercises::insert(
        conn,
        PKeyPolicy::Generate,
        course,
        "Exercise",
        page,
        chapter,
        0,
    )
    .await
    .unwrap();
    (page, exercise)
}

/// A submit of one item.
async fn pick(
    conn: &mut PgConnection,
    context: &PickerContext,
    target: LtiTarget,
    course_id: Option<Uuid>,
) -> Result<PickedItem, ControllerError> {
    let LtiTarget::Content(content) = target else {
        panic!("an exam is no course content");
    };
    super::pick(
        conn,
        context,
        &mut TitlesByVersion::new(),
        content,
        course_id,
    )
    .await
}

async fn hide_page(conn: &mut PgConnection, page: Uuid) {
    models::pages::edit_for_testing(conn, page, |it| it.hidden = true)
        .await
        .unwrap();
}

pub async fn rename_exercises(conn: &mut PgConnection, course: Uuid, name: &str) {
    let exercises = models::exercises::get_exercises_by_course_id(conn, course)
        .await
        .unwrap();
    assert!(!exercises.is_empty());
    for exercise in exercises {
        rename_exercise(conn, exercise.id, name).await;
    }
}

async fn rename_exercise(conn: &mut PgConnection, exercise: Uuid, name: &str) {
    models::exercises::edit_for_testing(conn, exercise, |it| it.name = name.to_string())
        .await
        .unwrap();
}

#[actix_web::test]
async fn a_course_is_listed_once_with_the_versions_that_the_account_may_edit() {
    fixture!(tx, fixture);
    assert_eq!(list(tx.as_mut(), &fixture.context).await.unwrap(), []);
    fixture
        .allow(tx.as_mut(), UserRole::Reviewer, fixture.english)
        .await;
    assert_eq!(list(tx.as_mut(), &fixture.context).await.unwrap(), []);

    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.finnish)
        .await;
    let courses = list(tx.as_mut(), &fixture.context).await.unwrap();
    assert_eq!(courses.len(), 1);
    assert_eq!(courses[0].title, "Kurssi");
    assert_eq!(courses[0].target, fixture.targets()[0].to_string());
    assert_eq!(courses[0].versions.len(), 1);
    let refused = content(tx.as_mut(), &fixture.context, fixture.english).await;
    assert_eq!(refused.unwrap_err().status_code(), StatusCode::FORBIDDEN);

    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    let courses = list(tx.as_mut(), &fixture.context).await.unwrap();
    assert_eq!(courses.len(), 1);
    let versions: Vec<_> = courses[0]
        .versions
        .iter()
        .map(|version| version.course_id)
        .collect();
    assert_eq!(versions, [fixture.english, fixture.finnish]);
}

#[actix_web::test]
async fn content_puts_what_is_on_the_front_page_in_the_chapter() {
    fixture!(tx, fixture);
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    let [_, page, exercise] = fixture.targets().map(|target| target.to_string());
    let front_page = LtiTarget::Content(CourseContent::Page(fixture.front_page));
    let chapter = LtiTarget::Content(CourseContent::Chapter(fixture.chapter));

    let found = content(tx.as_mut(), &fixture.context, fixture.english)
        .await
        .unwrap();
    assert_eq!(found.chapters.len(), 1);
    let found = &found.chapters[0];
    assert_eq!(found.target, Some(chapter.to_string()));
    assert_eq!(found.exercises.len(), 1);
    let on_front_page = found.exercises[0].target.parse().unwrap();
    let ordinary = found.pages.iter().find(|found| found.target == page);
    assert_eq!(ordinary.unwrap().exercises[0].target, exercise);
    let front_page_target = front_page.to_string();
    assert!(
        found
            .pages
            .iter()
            .all(|found| found.target != front_page_target)
    );
    let picked = pick(tx.as_mut(), &fixture.context, chapter, None)
        .await
        .unwrap();
    assert_eq!(picked.title, found.title);
    assert_eq!(picked.score_maximum, Some(2.0));
    pick(tx.as_mut(), &fixture.context, on_front_page, None)
        .await
        .unwrap();
    let refusal = fixture.refusal(tx.as_mut(), front_page).await;
    assert_eq!(refusal, StatusCode::NOT_FOUND);

    hide_page(tx.as_mut(), fixture.front_page).await;
    let found = content(tx.as_mut(), &fixture.context, fixture.english)
        .await
        .unwrap();
    assert_eq!(found.chapters[0].target, None);
    assert!(found.chapters[0].exercises.is_empty());
    let refusal = fixture.refusal(tx.as_mut(), chapter).await;
    assert_eq!(refusal, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn picking_needs_the_right_to_edit_a_version_that_has_the_target() {
    fixture!(tx, fixture);
    let [course, page, exercise] = fixture.targets();
    for target in [course, page, exercise] {
        let refusal = fixture.refusal(tx.as_mut(), target).await;
        assert_eq!(refusal, StatusCode::FORBIDDEN);
    }
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.finnish)
        .await;
    let picked = pick(tx.as_mut(), &fixture.context, course, None)
        .await
        .unwrap();
    assert_eq!(picked.title, "Kurssi");
    assert_eq!(picked.target, course);
    pick(tx.as_mut(), &fixture.context, exercise, None)
        .await
        .unwrap();
    // The page is in the English version only.
    let refusal = fixture.refusal(tx.as_mut(), page).await;
    assert_eq!(refusal, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn nothing_is_picked_that_learners_could_not_open() {
    fixture!(tx, fixture);
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    let [course, page, exercise] = fixture.targets();
    for target in [course, page, exercise] {
        pick(tx.as_mut(), &fixture.context, target, None)
            .await
            .unwrap();
    }
    let unknown = LtiTarget::Content(CourseContent::Page(Uuid::new_v4()));
    let refusal = fixture.refusal(tx.as_mut(), unknown).await;
    assert_eq!(refusal, StatusCode::NOT_FOUND);

    hide_page(tx.as_mut(), fixture.page).await;
    for target in [page, exercise] {
        let refusal = fixture.refusal(tx.as_mut(), target).await;
        assert_eq!(refusal, StatusCode::NOT_FOUND);
    }

    // The Finnish version stays open, but the account may not edit it.
    models::courses::edit_for_testing(tx.as_mut(), fixture.english, |it| it.is_draft = true)
        .await
        .unwrap();
    assert_eq!(list(tx.as_mut(), &fixture.context).await.unwrap(), []);
    let refusal = fixture.refusal(tx.as_mut(), course).await;
    assert_eq!(refusal, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn an_unpublished_course_is_not_published_by_picking_it() {
    fixture!(tx, fixture);
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    let registration = fixture.context.registration.id;
    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        tx.as_mut(),
        fixture.group,
        registration,
    )
    .await
    .unwrap()
    .unwrap();
    lti_course_publications::delete(tx.as_mut(), publication.id)
        .await
        .unwrap();
    assert_eq!(list(tx.as_mut(), &fixture.context).await.unwrap(), []);
    for target in fixture.targets() {
        let refusal = fixture.refusal(tx.as_mut(), target).await;
        assert_eq!(refusal, StatusCode::CONFLICT);
    }
    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        tx.as_mut(),
        fixture.group,
        registration,
    )
    .await
    .unwrap();
    assert_eq!(publication, None);
}

#[actix_web::test]
async fn the_title_comes_from_the_version_it_was_picked_in() {
    fixture!(tx, fixture);
    for course_id in [fixture.english, fixture.finnish] {
        fixture
            .allow(tx.as_mut(), UserRole::Teacher, course_id)
            .await;
    }
    rename_exercises(tx.as_mut(), fixture.finnish, "Tehtävä").await;
    let [course, page, exercise] = fixture.targets();
    let context = &fixture.context;
    let finnish = Some(fixture.finnish);
    let picked = pick(tx.as_mut(), context, course, finnish).await.unwrap();
    assert_eq!(picked.title, "Kurssi");
    let picked = pick(tx.as_mut(), context, exercise, finnish).await.unwrap();
    assert_eq!(picked.title, "Tehtävä");
    let picked = pick(tx.as_mut(), context, exercise, None).await.unwrap();
    assert_eq!(picked.title, "Exercise");
    // Another version, or an unknown one, does not refuse the pick.
    for course_id in [fixture.finnish, Uuid::new_v4()] {
        pick(tx.as_mut(), context, page, Some(course_id))
            .await
            .unwrap();
    }
}

#[actix_web::test]
async fn a_submit_loads_a_version_once_but_checks_every_item() {
    fixture!(tx, fixture);
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    let page = CourseContent::Page(fixture.page);
    let exercise = CourseContent::Exercise {
        exercise_language_group: fixture.exercise_group,
    };
    let mut titles = TitlesByVersion::new();
    super::pick(tx.as_mut(), &fixture.context, &mut titles, page, None)
        .await
        .unwrap();
    // Only a second load of the version would see the new name.
    rename_exercises(tx.as_mut(), fixture.english, "Renamed").await;
    let picked = super::pick(tx.as_mut(), &fixture.context, &mut titles, exercise, None)
        .await
        .unwrap();
    assert_eq!(picked.title, "Exercise");
    let picked = pick(tx.as_mut(), &fixture.context, exercise.into(), None)
        .await
        .unwrap();
    assert_eq!(picked.title, "Renamed");

    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        tx.as_mut(),
        fixture.group,
        fixture.context.registration.id,
    )
    .await
    .unwrap()
    .unwrap();
    lti_course_publications::delete(tx.as_mut(), publication.id)
        .await
        .unwrap();
    let refused = super::pick(tx.as_mut(), &fixture.context, &mut titles, exercise, None).await;
    assert_eq!(refused.unwrap_err().status_code(), StatusCode::CONFLICT);
    fixture.context.roles.clear();
    let refused = super::pick(tx.as_mut(), &fixture.context, &mut titles, exercise, None).await;
    assert_eq!(refused.unwrap_err().status_code(), StatusCode::FORBIDDEN);
}

#[test]
fn of_two_titles_of_a_target_the_first_wins() {
    let page = |title: &str| PickerPage {
        target: "page".to_string(),
        title: title.to_string(),
        exercises: vec![],
    };
    let titles = titles_of(PickerCourseContent {
        chapters: vec![],
        pages: vec![page("First"), page("Second")],
    });
    assert_eq!(titles["page"], "First");
}

#[actix_web::test]
async fn an_exercise_without_a_name_is_called_after_its_chapter_or_page() {
    fixture!(tx, fixture);
    fixture
        .allow(tx.as_mut(), UserRole::Teacher, fixture.english)
        .await;
    rename_exercises(tx.as_mut(), fixture.english, " ").await;
    let found = content(tx.as_mut(), &fixture.context, fixture.english)
        .await
        .unwrap();
    let chapter = &found.chapters[0];
    let page = LtiTarget::Content(CourseContent::Page(fixture.page)).to_string();
    let page = chapter
        .pages
        .iter()
        .find(|found| found.target == page)
        .unwrap();
    assert_eq!(page.title, "Ordinary page");
    for (exercise, title) in [
        (&chapter.exercises[0], &chapter.title),
        (&page.exercises[0], &page.title),
    ] {
        assert_eq!(exercise.title, *title);
        let target = exercise.target.parse().unwrap();
        let picked = pick(tx.as_mut(), &fixture.context, target, None)
            .await
            .unwrap();
        assert_eq!(picked.title, *title);
    }
}

pub async fn set_maximum(conn: &mut PgConnection, exercise: Uuid, maximum: i32) {
    models::exercises::edit_for_testing(conn, exercise, |it| it.score_maximum = maximum)
        .await
        .unwrap();
}

/// The exercises of the version on the front page of the chapter and on its ordinary page.
pub async fn exercises_of(conn: &mut PgConnection, fixture: &Fixture, course: Uuid) -> [Uuid; 2] {
    let exercises = models::exercises::get_exercises_by_course_id(conn, course)
        .await
        .unwrap();
    let is_ordinary = |exercise: &&models::exercises::Exercise| {
        exercise.exercise_language_group_id == Some(fixture.exercise_group)
    };
    let ordinary = exercises.iter().find(is_ordinary).unwrap().id;
    let on_front_page = exercises
        .iter()
        .find(|exercise| !is_ordinary(exercise))
        .unwrap()
        .id;
    [on_front_page, ordinary]
}

/// The maximum sent for a new learner who has answered every exercise of both versions and studies in
/// `course`.
async fn sent_maximum(
    conn: &mut PgConnection,
    fixture: &Fixture,
    target: LtiTarget,
    course: Uuid,
) -> Option<f64> {
    let learner = insert_learner(conn).await;
    let instances = models::course_instances::get_course_instances_for_course(conn, course)
        .await
        .unwrap();
    let enrollment = NewCourseInstanceEnrollment {
        user_id: learner,
        course_id: course,
        course_instance_id: instances[0].id,
    };
    course_instance_enrollments::insert_enrollment_and_set_as_current(conn, enrollment)
        .await
        .unwrap();
    for version in [fixture.english, fixture.finnish] {
        for exercise in models::exercises::get_exercises_by_course_id(conn, version)
            .await
            .unwrap()
        {
            answer(conn, learner, version, exercise.id).await;
        }
    }
    score_of(conn, target, learner)
        .await
        .and_then(|score| score.points)
        .map(|points| points.maximum)
}

/// The titles under the target of `exercise_group` in the version's content.
async fn exercises_offered(
    conn: &mut PgConnection,
    fixture: &Fixture,
    course: Uuid,
) -> Vec<String> {
    let [_, _, target] = fixture.targets();
    let content = content(conn, &fixture.context, course).await.unwrap();
    content
        .chapters
        .into_iter()
        .flat_map(|chapter| {
            let on_pages = chapter.pages.into_iter().flat_map(|page| page.exercises);
            chapter.exercises.into_iter().chain(on_pages)
        })
        .filter(|exercise| exercise.target == target.to_string())
        .map(|exercise| exercise.title)
        .collect()
}

async fn insert_learner(conn: &mut PgConnection) -> Uuid {
    models::users::insert(
        conn,
        PKeyPolicy::Generate,
        &format!("{}@example.com", Uuid::new_v4()),
        None,
        None,
    )
    .await
    .unwrap()
}

/// A completed answer worth no points.
async fn answer(conn: &mut PgConnection, learner: Uuid, course: Uuid, exercise: Uuid) {
    let state = models::user_exercise_states::get_or_create_user_exercise_state(
        conn,
        learner,
        exercise,
        Some(course),
        None,
    )
    .await
    .unwrap();
    models::user_exercise_states::update(
        conn,
        UserExerciseStateUpdate {
            id: state.id,
            score_given: Some(0.0),
            activity_progress: ActivityProgress::Completed,
            reviewing_stage: state.reviewing_stage,
            grading_progress: GradingProgress::FullyGraded,
        },
    )
    .await
    .unwrap();
}

/// What would be sent for the learner now, in points.
async fn score_of(
    conn: &mut PgConnection,
    target: LtiTarget,
    learner: Uuid,
) -> Option<LearnerScore> {
    score_in_mode(conn, target, LtiReportMode::Points, learner).await
}

async fn score_in_mode(
    conn: &mut PgConnection,
    target: LtiTarget,
    report_mode: LtiReportMode,
    learner: Uuid,
) -> Option<LearnerScore> {
    match TargetScoreSource
        .score(conn, &target, report_mode, learner)
        .await
        .unwrap()
    {
        ScoreOutcome::Send(score) => Some(score),
        _ => None,
    }
}

#[actix_web::test]
async fn the_maximum_is_the_one_sent_for_a_learner_of_the_picked_version() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let author = fixture.context.user_id;
    let (english, finnish) = (fixture.english, fixture.finnish);
    for course in [english, finnish] {
        fixture.allow(conn, UserRole::Teacher, course).await;
    }
    for (course, maximums) in [(english, [3, 4]), (finnish, [30, 40])] {
        let exercises = exercises_of(conn, &fixture, course).await;
        for (exercise, maximum) in exercises.into_iter().zip(maximums) {
            set_maximum(conn, exercise, maximum).await;
        }
    }
    let chapter = fixture.chapter;
    let (outside, exercise) =
        insert_ordinary_page(conn, author, english, chapter, "/outside").await;
    set_maximum(conn, exercise, 8).await;
    models::pages::edit_for_testing(conn, outside, |it| it.chapter_id = None)
        .await
        .unwrap();
    models::exercises::edit_for_testing(conn, exercise, |it| it.chapter_id = None)
        .await
        .unwrap();
    let deleted = models::exercises::insert(
        conn,
        PKeyPolicy::Generate,
        english,
        "Deleted",
        fixture.page,
        chapter,
        1,
    )
    .await
    .unwrap();
    set_maximum(conn, deleted, 16).await;
    let now = Some(Utc::now());
    models::exercises::edit_for_testing(conn, deleted, |it| it.deleted_at = now)
        .await
        .unwrap();

    let finnish_chapter = lti_course_publications::get_pickable_chapters(conn, finnish)
        .await
        .unwrap()[0]
        .id;
    let [course, page, exercise] = fixture.targets();
    for (target, version, expected) in [
        (course, english, 7.0),
        (
            LtiTarget::Content(CourseContent::Chapter(chapter)),
            english,
            7.0,
        ),
        (page, english, 4.0),
        (
            LtiTarget::Content(CourseContent::Page(outside)),
            english,
            8.0,
        ),
        (exercise, english, 4.0),
        (course, finnish, 70.0),
        (
            LtiTarget::Content(CourseContent::Chapter(finnish_chapter)),
            finnish,
            70.0,
        ),
        (exercise, finnish, 40.0),
    ] {
        let asked_for = fixture.maximum(conn, target, version).await;
        assert_eq!(asked_for, Some(expected), "{target} in {version}");
        let sent = sent_maximum(conn, &fixture, target, version).await;
        assert_eq!(asked_for, sent, "{target} in {version}");
    }
}

#[actix_web::test]
async fn of_two_versions_of_an_exercise_in_a_course_only_the_one_that_opens_counts() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let english = fixture.english;
    fixture.allow(conn, UserRole::Teacher, english).await;
    let [_, first] = exercises_of(conn, &fixture, english).await;
    let second = models::exercises::insert(
        conn,
        PKeyPolicy::Generate,
        english,
        "Second",
        fixture.page,
        fixture.chapter,
        1,
    )
    .await
    .unwrap();
    models::exercises::edit_for_testing(conn, second, |it| {
        it.exercise_language_group_id = Some(fixture.exercise_group);
    })
    .await
    .unwrap();
    // A launch opens the one with the lowest id.
    let [opened, other] = if first < second {
        [first, second]
    } else {
        [second, first]
    };
    let opened_name = models::exercises::get_by_id(conn, opened)
        .await
        .unwrap()
        .name;
    assert_eq!(
        exercises_offered(conn, &fixture, english).await,
        [opened_name]
    );
    set_maximum(conn, opened, 4).await;
    set_maximum(conn, other, 16).await;
    let [_, _, target] = fixture.targets();
    let column = fixture.maximum(conn, target, english).await;
    assert_eq!(column, Some(4.0));

    for (exercise, expected) in [(other, None), (opened, column)] {
        let learner = insert_learner(conn).await;
        answer(conn, learner, english, exercise).await;
        let sent = score_of(conn, target, learner).await;
        assert_eq!(
            sent.and_then(|score| score.points)
                .map(|points| points.maximum),
            expected
        );
    }

    // The other one is not offered in its place, because the launch would not open it.
    let page = insert_ordinary_page(
        conn,
        fixture.context.user_id,
        english,
        fixture.chapter,
        "/chapter-1/hidden",
    )
    .await
    .0;
    hide_page(conn, page).await;
    models::exercises::edit_for_testing(conn, opened, |it| it.page_id = page)
        .await
        .unwrap();
    assert!(exercises_offered(conn, &fixture, english).await.is_empty());
}

#[actix_web::test]
async fn the_maximum_comes_from_the_version_that_the_title_comes_from() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let (english, finnish) = (fixture.english, fixture.finnish);
    for course in [english, finnish] {
        fixture.allow(conn, UserRole::Teacher, course).await;
    }
    let [_, in_english] = exercises_of(conn, &fixture, english).await;
    let [_, in_finnish] = exercises_of(conn, &fixture, finnish).await;
    set_maximum(conn, in_english, 4).await;
    set_maximum(conn, in_finnish, 40).await;
    rename_exercise(conn, in_finnish, "Tehtävä").await;
    let [_, page, exercise] = fixture.targets();
    assert_eq!(fixture.maximum(conn, exercise, finnish).await, Some(40.0));
    // The page is in the English version only.
    assert_eq!(fixture.maximum(conn, page, finnish).await, Some(4.0));

    let page = models::exercises::get_by_id(conn, in_finnish)
        .await
        .unwrap()
        .page_id;
    hide_page(conn, page).await;
    let picked = pick(conn, &fixture.context, exercise, Some(finnish))
        .await
        .unwrap();
    assert_eq!(picked.title, "Exercise");
    assert_eq!(picked.score_maximum, Some(4.0));
}

#[actix_web::test]
async fn an_item_without_points_is_added_without_a_maximum() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let english = fixture.english;
    fixture.allow(conn, UserRole::Teacher, english).await;
    let [_, ordinary] = exercises_of(conn, &fixture, english).await;
    set_maximum(conn, ordinary, 0).await;
    let [course, page, exercise] = fixture.targets();
    for target in [page, exercise] {
        assert_eq!(fixture.maximum(conn, target, english).await, None);
    }
    assert_eq!(fixture.maximum(conn, course, english).await, Some(1.0));
}

#[actix_web::test]
async fn only_the_whole_course_gets_the_maximum_of_what_it_reports() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let english = fixture.english;
    fixture.allow(conn, UserRole::Teacher, english).await;
    let [course, page, exercise] = fixture.targets();
    let others = [
        page,
        exercise,
        LtiTarget::Content(CourseContent::Chapter(fixture.chapter)),
    ];
    let mut maximums_of_others = vec![];
    for target in others {
        maximums_of_others.push(fixture.maximum(conn, target, english).await);
    }

    let learner = insert_learner(conn).await;
    let completion = NewCourseModuleCompletion {
        course_id: english,
        course_module_id: models::course_modules::get_default_by_course_id(conn, english)
            .await
            .unwrap()
            .id,
        user_id: learner,
        completion_date: Utc::now(),
        completion_registration_attempt_date: None,
        completion_language: "en".to_string(),
        eligible_for_ects: true,
        email: "student@example.com".to_string(),
        grade: Some(3),
        passed: true,
    };
    let granter = CourseModuleCompletionGranter::Automatic;
    let completion =
        course_module_completions::insert(conn, PKeyPolicy::Generate, &completion, granter)
            .await
            .unwrap();
    course_module_completions::update_prerequisite_modules_completed(conn, completion.id, true)
        .await
        .unwrap();

    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        fixture.group,
        fixture.context.registration.id,
    )
    .await
    .unwrap()
    .unwrap();
    for (mode, expected) in [
        (LtiReportMode::Completion, 1.0),
        (LtiReportMode::Grade, 5.0),
    ] {
        lti_course_publications::update_report_mode(conn, publication.id, mode)
            .await
            .unwrap();
        let column = fixture.maximum(conn, course, english).await;
        assert_eq!(column, Some(expected));
        let sent = score_in_mode(conn, course, mode, learner).await.unwrap();
        assert_eq!(sent.points.map(|points| points.maximum), column);
        for (target, maximum) in others.into_iter().zip(&maximums_of_others) {
            assert_eq!(fixture.maximum(conn, target, english).await, *maximum);
        }
    }
}

#[actix_web::test]
async fn no_maximum_is_given_while_scores_are_not_sent() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let english = fixture.english;
    fixture.allow(conn, UserRole::Teacher, english).await;
    let registration = fixture.context.registration.id;
    let publication = lti_course_publications::publish(conn, fixture.group, registration, false)
        .await
        .unwrap();
    let [course, page, exercise] = fixture.targets();
    for target in [
        course,
        LtiTarget::Content(CourseContent::Chapter(fixture.chapter)),
        page,
        exercise,
    ] {
        assert_eq!(fixture.maximum(conn, target, english).await, None);
    }
    let after = lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        fixture.group,
        registration,
    )
    .await
    .unwrap();
    assert_eq!(after, Some(publication));
}
