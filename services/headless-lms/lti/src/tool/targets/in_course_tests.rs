use chrono::{TimeDelta, Utc};
use headless_lms_authorization::authorize_access_to_course_material;
use headless_lms_models::chapters::DatabaseChapter;
use headless_lms_models::course_background_questions::CourseBackgroundQuestionType;
use headless_lms_models::courses::{Course, NewCourse};
use headless_lms_models::exercises::Exercise;
use headless_lms_models::library::copying::copy_course;
use headless_lms_models::library::language_versions::membership;
use headless_lms_models::library::language_versions::types::{
    JoinLanguageVersionRequest, SplitLanguageVersionRequest,
};
use headless_lms_models::pages::{Page, PageVisibility};
use headless_lms_models::test_helper::*;
use headless_lms_models::{PKeyPolicy, insert_data};

use super::*;
use crate::LtiTarget;
use crate::tool::targets;

/// A course published to `registration`, in English and Finnish.
struct Fixture {
    org: Uuid,
    registration: Uuid,
    english: Uuid,
    finnish: Uuid,
    language_group: Uuid,
    chapter: Uuid,
    page: Uuid,
    finnish_page: Uuid,
    exercise: Uuid,
    exercise_group: Uuid,
    finnish_exercise: Uuid,
}

macro_rules! fixture {
    ($tx:ident, $fixture:ident) => {
        insert_data!(:tx, user: teacher, :org, :course, instance: _instance, :course_module, :chapter, :page, :exercise);
        let mut $tx = tx;
        let $fixture = Fixture::new($tx.as_mut(), teacher, org, [course, chapter, page, exercise]).await;
    };
}

impl Fixture {
    async fn new(
        conn: &mut PgConnection,
        teacher: Uuid,
        org: Uuid,
        [english, chapter, page, exercise]: [Uuid; 4],
    ) -> Self {
        // Only the default instance, as in most courses.
        for instance in models::course_instances::get_course_instances_for_course(conn, english)
            .await
            .unwrap()
        {
            if instance.name.is_some() {
                models::course_instances::delete(conn, instance.id)
                    .await
                    .unwrap();
            }
        }
        let finnish = copy_course(conn, english, &version_in(org, "fi"), true, teacher)
            .await
            .unwrap();
        let exercise_group = models::exercises::get_by_id(conn, exercise)
            .await
            .unwrap()
            .exercise_language_group_id
            .unwrap();
        let finnish_exercise = models::exercises::get_exercises_by_course_id(conn, finnish.id)
            .await
            .unwrap()
            .into_iter()
            .find(|copy| copy.exercise_language_group_id == Some(exercise_group))
            .unwrap();
        let registration = insert_lti_platform_registration(conn).await.id;
        lti_course_publications::publish(
            conn,
            finnish.course_language_group_id,
            registration,
            true,
        )
        .await
        .unwrap();
        Self {
            org,
            registration,
            english,
            finnish: finnish.id,
            language_group: finnish.course_language_group_id,
            chapter,
            page,
            finnish_page: finnish_exercise.page_id,
            exercise,
            exercise_group,
            finnish_exercise: finnish_exercise.id,
        }
    }

    fn targets(&self) -> [LtiTarget; 4] {
        [
            LtiTarget::Content(CourseContent::Course {
                language_group: self.language_group,
            }),
            LtiTarget::Content(CourseContent::Chapter(self.chapter)),
            LtiTarget::Content(CourseContent::Page(self.page)),
            LtiTarget::Content(CourseContent::Exercise {
                exercise_language_group: self.exercise_group,
            }),
        ]
    }

    /// What the launch and the continue page say, which must agree.
    async fn refusal(
        &self,
        conn: &mut PgConnection,
        target: LtiTarget,
        registration: Uuid,
    ) -> Option<LtiErrorCode> {
        let at_launch = targets::check(conn, target, registration)
            .await
            .err()
            .map(|error| error.rejection().unwrap());
        let at_continue = targets::resolve(conn, target, registration, Some(Uuid::new_v4()), None)
            .await
            .err()
            .map(|error| error.rejection().unwrap());
        assert_eq!(at_launch, at_continue);
        at_launch
    }

    async fn assert_refused(
        &self,
        conn: &mut PgConnection,
        registration: Uuid,
        code: LtiErrorCode,
    ) {
        for target in self.targets() {
            let refusal = self.refusal(conn, target, registration).await;
            assert_eq!(refusal, Some(code), "{target}");
        }
    }
}

fn version_in(org: Uuid, language_code: &str) -> NewCourse {
    NewCourse {
        name: "Kurssi".to_string(),
        slug: Uuid::new_v4().to_string(),
        organization_id: org,
        language_code: language_code.to_string(),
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
    }
}

async fn edit_course(conn: &mut PgConnection, id: Uuid, edit: impl FnOnce(&mut Course)) {
    models::courses::edit_for_testing(conn, id, edit)
        .await
        .unwrap();
}

/// Leaves the page without a course.
async fn move_page_to_exam(conn: &mut PgConnection, page: Uuid, exam: Uuid) {
    models::pages::edit_for_testing(conn, page, |page| {
        page.course_id = None;
        page.chapter_id = None;
        page.exam_id = Some(exam);
    })
    .await
    .unwrap();
}

/// Enrolling reads only the user from it.
fn link_of(user_id: Uuid) -> LtiUserLink {
    let now = Utc::now();
    LtiUserLink {
        id: Uuid::new_v4(),
        created_at: now,
        updated_at: now,
        deleted_at: None,
        lti_platform_registration_id: Uuid::new_v4(),
        sub: "learner".to_string().into(),
        user_id,
        last_used_at: now,
        unlinked_by: None,
    }
}

async fn learner(conn: &mut PgConnection) -> Uuid {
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

async fn current_course(conn: &mut PgConnection, user: Uuid, course: Uuid) -> Option<Uuid> {
    models::user_course_settings::get_user_course_settings_by_course_id(conn, user, course)
        .await
        .unwrap()
        .map(|settings| settings.current_course_id)
}

#[tokio::test]
async fn a_published_course_opens_with_everything_in_it_but_only_from_its_platform() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    for target in fixture.targets() {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, None, "{target}");
    }

    let unpublished = insert_lti_platform_registration(conn).await.id;
    fixture
        .assert_refused(conn, unpublished, LtiErrorCode::TargetNotPublished)
        .await;

    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        fixture.language_group,
        fixture.registration,
    )
    .await
    .unwrap()
    .unwrap();
    lti_course_publications::delete(conn, publication.id)
        .await
        .unwrap();
    fixture
        .assert_refused(conn, fixture.registration, LtiErrorCode::TargetNotPublished)
        .await;
}

#[tokio::test]
async fn a_draft_is_never_opened() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    edit_course(conn, fixture.english, |it| it.is_draft = true).await;
    let [course, chapter, page, exercise] = fixture.targets();
    // The version that is not a draft still opens, even for those who studied in the draft.
    enroll(conn, &link_of(user), fixture.english).await.unwrap();
    for target in [course, exercise] {
        let opened = targets::resolve(conn, target, fixture.registration, Some(user), Some("en"))
            .await
            .unwrap();
        assert_eq!(opened.course_to_enroll, Some(fixture.finnish));
    }
    for target in [chapter, page] {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, Some(LtiErrorCode::TargetNotPublished));
    }

    edit_course(conn, fixture.finnish, |it| it.is_draft = true).await;
    fixture
        .assert_refused(conn, fixture.registration, LtiErrorCode::TargetNotPublished)
        .await;
}

#[tokio::test]
async fn what_is_deleted_or_unknown_is_not_found() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let [_, chapter, page, exercise] = fixture.targets();
    #[derive(PartialEq)]
    enum Deleted {
        Exercise,
        Chapter,
        Page,
    }
    let now = Some(Utc::now());
    for (deleted, target) in [
        (Deleted::Exercise, exercise),
        (Deleted::Chapter, chapter),
        (Deleted::Page, page),
    ] {
        match deleted {
            Deleted::Exercise => {
                let edit = |it: &mut Exercise| it.deleted_at = now;
                models::exercises::edit_for_testing(conn, fixture.exercise, edit).await
            }
            Deleted::Chapter => {
                let edit = |it: &mut DatabaseChapter| it.deleted_at = now;
                models::chapters::edit_for_testing(conn, fixture.chapter, edit).await
            }
            Deleted::Page => {
                let edit = |it: &mut Page| it.deleted_at = now;
                models::pages::edit_for_testing(conn, fixture.page, edit).await
            }
        }
        .unwrap();
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        // The exercise is still in the other language version.
        let expected = (deleted != Deleted::Exercise).then_some(LtiErrorCode::TargetNotFound);
        assert_eq!(refusal, expected, "{target}");
    }
    for id in [fixture.english, fixture.finnish] {
        edit_course(conn, id, |it| it.deleted_at = Some(Utc::now())).await;
    }
    fixture
        .assert_refused(conn, fixture.registration, LtiErrorCode::TargetNotFound)
        .await;

    let unknown = Uuid::new_v4();
    for target in [
        LtiTarget::Content(CourseContent::Course {
            language_group: unknown,
        }),
        LtiTarget::Content(CourseContent::Chapter(unknown)),
        LtiTarget::Content(CourseContent::Page(unknown)),
        LtiTarget::Content(CourseContent::Exercise {
            exercise_language_group: unknown,
        }),
    ] {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, Some(LtiErrorCode::TargetNotFound));
    }
}

#[tokio::test]
async fn an_exam_opens_its_page_and_enrolls_into_nothing() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let exam = insert_lti_test_exam(conn, fixture.org).await;
    let target = LtiTarget::Exam(exam);
    let refusal = fixture.refusal(conn, target, fixture.registration).await;
    assert_eq!(refusal, Some(LtiErrorCode::TargetNotPublished));

    models::lti::lti_exam_publications::upsert(conn, exam, fixture.registration, true)
        .await
        .unwrap();
    let without_page = targets::resolve(conn, target, fixture.registration, Some(user), None)
        .await
        .unwrap_err();
    assert_eq!(without_page.rejection(), Some(LtiErrorCode::TargetNotFound));

    move_page_to_exam(conn, fixture.finnish_page, exam).await;
    let organization = models::organizations::get_organization(conn, fixture.org)
        .await
        .unwrap()
        .slug;
    let opened = targets::resolve(conn, target, fixture.registration, Some(user), None)
        .await
        .unwrap();
    assert_eq!(opened.path, format!("/org/{organization}/exams/{exam}"));
    assert_eq!(opened.course_to_enroll, None);
}

#[tokio::test]
async fn an_exam_page_is_not_a_course_page() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let exam = insert_lti_test_exam(conn, fixture.org).await;
    move_page_to_exam(conn, fixture.finnish_page, exam).await;
    let refusal = fixture
        .refusal(
            conn,
            LtiTarget::Content(CourseContent::Page(fixture.finnish_page)),
            fixture.registration,
        )
        .await;
    assert_eq!(refusal, Some(LtiErrorCode::TargetNotFound));
}

#[tokio::test]
async fn a_learner_gets_the_version_they_study_in_or_else_the_one_in_their_language() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let [course, chapter, page, exercise] = fixture.targets();
    let (english, finnish) = (fixture.english, fixture.finnish);
    // Both were inserted in one transaction, which makes them equally old.
    edit_course(conn, english, |it| it.created_at -= TimeDelta::days(1)).await;
    let new = learner(conn).await;
    let enrolled = learner(conn).await;
    enroll(conn, &link_of(enrolled), finnish).await.unwrap();

    for (target, user, locale, expected) in [
        (course, new, None, english),
        (course, new, Some("fi"), finnish),
        (course, new, Some("fi_FI"), finnish),
        (course, new, Some("sv"), english),
        // Unchecked text from the platform that names no language of the course.
        (course, new, Some(""), english),
        (course, new, Some("fi/../../x"), english),
        (course, new, Some("' OR 1=1 --"), english),
        (course, enrolled, Some("en"), finnish),
        (exercise, new, None, english),
        (exercise, new, Some("fi-FI"), finnish),
        (exercise, enrolled, None, finnish),
        // These name a version, which a new learner gets whatever their language is.
        (chapter, new, Some("fi"), english),
        (chapter, enrolled, None, finnish),
        (page, new, Some("fi"), english),
        (page, enrolled, None, finnish),
    ] {
        let opened = targets::resolve(conn, target, fixture.registration, Some(user), locale)
            .await
            .unwrap();
        assert_eq!(
            opened.course_to_enroll,
            Some(expected),
            "{target} {locale:?}"
        );
    }

    // Nobody is signed in.
    for (locale, expected) in [(None, english), (Some("fi"), finnish)] {
        let opened = targets::resolve(conn, course, fixture.registration, None, locale)
            .await
            .unwrap();
        assert_eq!(opened.course_to_enroll, Some(expected), "{locale:?}");
    }

    // What exists in one version only opens there.
    LtiToolChange::DeleteExercise(fixture.finnish_exercise)
        .apply(conn)
        .await
        .unwrap();
    let opened = targets::resolve(conn, exercise, fixture.registration, Some(enrolled), None)
        .await
        .unwrap();
    assert_eq!(opened.course_to_enroll, Some(english));
}

#[tokio::test]
async fn the_path_leads_to_the_page_or_the_exercise_on_it() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let organization = models::organizations::get_organization(conn, fixture.org)
        .await
        .unwrap()
        .slug;
    let course_slug = models::courses::get_course(conn, fixture.finnish)
        .await
        .unwrap()
        .slug;
    let course = format!("/org/{organization}/courses/{course_slug}");
    let user = learner(conn).await;
    enroll(conn, &link_of(user), fixture.finnish).await.unwrap();
    let front_page = models::pages::get_all_by_course_id_and_visibility(
        conn,
        fixture.finnish,
        PageVisibility::Any,
    )
    .await
    .unwrap()
    .into_iter()
    .find(|page| page.url_path == "/")
    .unwrap()
    .id;
    let [whole_course, chapter, page, exercise] = fixture.targets();
    for (target, expected) in [
        (whole_course, course.clone()),
        (
            LtiTarget::Content(CourseContent::Page(front_page)),
            course.clone(),
        ),
        (chapter, format!("{course}/page")),
        (page, format!("{course}/page")),
        (
            exercise,
            format!("{course}/page#{}", fixture.finnish_exercise),
        ),
    ] {
        let opened = targets::resolve(conn, target, fixture.registration, Some(user), None)
            .await
            .unwrap();
        assert_eq!(opened.path, expected);
    }
}

#[tokio::test]
async fn enrolling_never_changes_what_the_learner_chose_or_skips_a_question() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    enroll(conn, &link_of(user), fixture.finnish).await.unwrap();
    assert_eq!(
        current_course(conn, user, fixture.english).await,
        Some(fixture.finnish)
    );
    enroll(conn, &link_of(user), fixture.english).await.unwrap();
    assert_eq!(
        current_course(conn, user, fixture.english).await,
        Some(fixture.finnish)
    );

    let asked = learner(conn).await;
    edit_course(conn, fixture.finnish, |it| it.ask_marketing_consent = true).await;
    enroll(conn, &link_of(asked), fixture.finnish)
        .await
        .unwrap();
    assert_eq!(current_course(conn, asked, fixture.finnish).await, None);

    models::course_background_questions::insert(
        conn,
        PKeyPolicy::Generate,
        fixture.english,
        "Why?",
        CourseBackgroundQuestionType::Text,
    )
    .await
    .unwrap();
    enroll(conn, &link_of(asked), fixture.english)
        .await
        .unwrap();
    assert_eq!(current_course(conn, asked, fixture.english).await, None);
}

#[tokio::test]
async fn a_failed_enrollment_leaves_the_callers_transaction_usable() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let no_such_user = link_of(Uuid::new_v4());
    assert!(enroll(conn, &no_such_user, fixture.english).await.is_err());
    enroll(conn, &link_of(user), fixture.english).await.unwrap();
    assert_eq!(
        current_course(conn, user, fixture.english).await,
        Some(fixture.english)
    );
}

#[tokio::test]
async fn enrolling_waits_for_a_simultaneous_enrollment_and_keeps_it() {
    let database = recreate_isolated_database("lti_enrolling").await;
    let mut conn = PgConnection::connect(&database).await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    insert_data!(tx: tx; user: teacher);
    insert_data!(tx: tx, user: teacher; org: org);
    insert_data!(tx: tx, user: teacher, org: org; course: course);
    insert_data!(tx: tx, user: teacher, org: org, course: course; instance: _instance, :course_module, :chapter, :page, :exercise);
    let fixture = Fixture::new(tx.as_mut(), teacher, org, [course, chapter, page, exercise]).await;
    let user = learner(tx.as_mut()).await;
    tx.commit().await.unwrap();

    // The learner picks Finnish in another tab, which is not committed yet.
    let mut choosing = conn.begin().await.unwrap();
    let instance = models::course_instances::get_course_instances_for_course(
        choosing.as_mut(),
        fixture.finnish,
    )
    .await
    .unwrap()
    .remove(0);
    models::library::course_instances::enroll(choosing.as_mut(), user, instance.id, &[])
        .await
        .unwrap();
    let english = fixture.english;
    let launching = tokio::spawn(async move {
        let mut conn = PgConnection::connect(&database).await.unwrap();
        let mut tx = conn.begin().await.unwrap();
        enroll(tx.as_mut(), &link_of(user), english).await.unwrap();
        tx.commit().await.unwrap();
    });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!launching.is_finished(), "it must wait for the other one");
    choosing.commit().await.unwrap();
    launching.await.unwrap();

    let mut tx = conn.begin().await.unwrap();
    let conn: &mut PgConnection = tx.as_mut();
    assert_eq!(
        current_course(conn, user, english).await,
        Some(fixture.finnish)
    );
    let enrolled = models::course_instance_enrollments::get_by_user_id(conn, user)
        .await
        .unwrap();
    let enrolled: Vec<Uuid> = enrolled.iter().map(|it| it.course_id).collect();
    assert_eq!(enrolled, [fixture.finnish]);
}

#[tokio::test]
async fn every_norwegian_locale_finds_a_norwegian_version_and_the_exact_one_first() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let [course, ..] = fixture.targets();
    let (english, other) = (fixture.english, fixture.finnish);
    // Both were inserted in one transaction, which makes them equally old.
    edit_course(conn, english, |it| it.created_at -= TimeDelta::days(1)).await;
    for (first, second, cases) in [
        (
            "en",
            "no",
            [
                ("no", other),
                ("nb_NO", other),
                ("nn", other),
                ("da", english),
            ],
        ),
        (
            "nb",
            "nn",
            [
                ("no", english),
                ("nb", english),
                ("nn-NO", other),
                ("en", english),
            ],
        ),
    ] {
        for (version, code) in [(english, first), (other, second)] {
            edit_course(conn, version, |it| it.language_code = code.to_string()).await;
        }
        for (locale, expected) in cases {
            let opened =
                targets::resolve(conn, course, fixture.registration, Some(user), Some(locale))
                    .await
                    .unwrap();
            assert_eq!(
                opened.course_to_enroll,
                Some(expected),
                "{first} {second} {locale}"
            );
        }
    }
}

#[tokio::test]
async fn a_learner_chooses_between_several_instances() {
    fixture!(tx, fixture);
    let user = learner(tx.as_mut()).await;
    let english = fixture.english;
    insert_data!(tx: tx, user: user, org: _org, course: english; instance: _second);
    let conn: &mut PgConnection = tx.as_mut();
    enroll(conn, &link_of(user), english).await.unwrap();
    assert_eq!(current_course(conn, user, english).await, None);
}

async fn may_view(conn: &mut PgConnection, user: Option<Uuid>, course: Uuid) -> bool {
    authorize_access_to_course_material(conn, user, course)
        .await
        .is_ok()
}

async fn need_join_code(conn: &mut PgConnection, courses: &[Uuid]) {
    for course in courses {
        edit_course(conn, *course, |it| it.is_joinable_by_code_only = true).await;
    }
}

#[tokio::test]
async fn only_a_launch_of_ones_own_stands_in_for_the_join_code() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let launched = learner(conn).await;
    let other = learner(conn).await;
    let courses = [fixture.english, fixture.finnish];
    need_join_code(conn, &courses).await;
    assert!(!may_view(conn, Some(launched), fixture.english).await);
    grant_access(conn, &link_of(launched), fixture.english)
        .await
        .unwrap();
    for (user, expected) in [(Some(launched), true), (Some(other), false), (None, false)] {
        for course in courses {
            assert_eq!(may_view(conn, user, course).await, expected);
        }
    }

    // A draft stays closed to them.
    edit_course(conn, fixture.english, |it| it.is_draft = true).await;
    assert!(!may_view(conn, Some(launched), fixture.english).await);
}

#[tokio::test]
async fn a_version_added_later_opens_after_the_next_launch() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let link = link_of(user);
    grant_access(conn, &link, fixture.english).await.unwrap();
    let new_version = version_in(fixture.org, "sv");
    let swedish = copy_course(conn, fixture.english, &new_version, true, user)
        .await
        .unwrap()
        .id;
    let courses = [fixture.english, fixture.finnish, swedish];
    need_join_code(conn, &courses).await;
    assert!(may_view(conn, Some(user), fixture.finnish).await);
    assert!(!may_view(conn, Some(user), swedish).await);

    for _ in 0..2 {
        grant_access(conn, &link, fixture.finnish).await.unwrap();
        for course in courses {
            assert!(may_view(conn, Some(user), course).await);
        }
        let rows = models::join_code_uses::get_course_ids_by_user_id(conn, user)
            .await
            .unwrap();
        assert_eq!(rows.len(), 3);
    }
}

#[tokio::test]
async fn joining_and_splitting_versions_neither_removes_nor_widens_access() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let new_course = version_in(fixture.org, "sv");
    let unrelated = copy_course(conn, fixture.english, &new_course, false, user)
        .await
        .unwrap();
    let unrelated_group = unrelated.course_language_group_id;
    // The group was once published to the same platform.
    let publication =
        lti_course_publications::publish(conn, unrelated_group, fixture.registration, true)
            .await
            .unwrap();
    lti_course_publications::delete(conn, publication.id)
        .await
        .unwrap();
    need_join_code(conn, &[fixture.english, fixture.finnish, unrelated.id]).await;
    grant_access(conn, &link_of(user), fixture.english)
        .await
        .unwrap();

    let preview = membership::split_preview(conn, fixture.language_group, fixture.finnish)
        .await
        .unwrap();
    let split = SplitLanguageVersionRequest {
        course_id: fixture.finnish,
        expected_student_count: preview.expected_student_count,
    };
    membership::split_course(conn, fixture.language_group, user, &split)
        .await
        .unwrap();
    let preview = membership::join_preview(conn, unrelated_group, fixture.english)
        .await
        .unwrap();
    let join = JoinLanguageVersionRequest {
        course_id: fixture.english,
        expected_student_count: preview.expected_student_count,
    };
    membership::join_course(conn, unrelated_group, user, &join)
        .await
        .unwrap();

    assert!(may_view(conn, Some(user), fixture.english).await);
    assert!(may_view(conn, Some(user), fixture.finnish).await);
    assert!(!may_view(conn, Some(user), unrelated.id).await);
}

/// What the warning in the join and split dialogs says about links on platforms.
#[tokio::test]
async fn joining_and_splitting_versions_carry_no_publication_over() {
    fixture!(tx, fixture);
    let conn: &mut PgConnection = tx.as_mut();
    let user = learner(conn).await;
    let [course_link, chapter, page, exercise] = fixture.targets();
    let finnish_page = LtiTarget::Content(CourseContent::Page(fixture.finnish_page));

    let preview = membership::split_preview(conn, fixture.language_group, fixture.finnish)
        .await
        .unwrap();
    assert!(preview.is_published_to_platforms);
    let split = SplitLanguageVersionRequest {
        course_id: fixture.finnish,
        expected_student_count: preview.expected_student_count,
    };
    membership::split_course(conn, fixture.language_group, user, &split)
        .await
        .unwrap();
    for (target, expected) in [
        (course_link, None),
        (page, None),
        (exercise, None),
        (finnish_page, Some(LtiErrorCode::TargetNotPublished)),
    ] {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, expected, "{target}");
    }

    // The Finnish version is alone and unpublished now, the English one alone and published.
    let finnish_group = models::courses::get_course_language_group_id(conn, fixture.finnish)
        .await
        .unwrap();
    let preview = membership::join_preview(conn, fixture.language_group, fixture.finnish)
        .await
        .unwrap();
    assert!(!preview.is_published_to_platforms);
    let preview = membership::join_preview(conn, finnish_group, fixture.english)
        .await
        .unwrap();
    assert!(preview.is_published_to_platforms);
    assert!(preview.left_language_versions.is_empty());
    let join = JoinLanguageVersionRequest {
        course_id: fixture.english,
        expected_student_count: preview.expected_student_count,
    };
    membership::join_course(conn, finnish_group, user, &join)
        .await
        .unwrap();
    let not_found = Some(LtiErrorCode::TargetNotFound);
    let refusal = fixture
        .refusal(conn, course_link, fixture.registration)
        .await;
    assert_eq!(refusal, not_found);
    for target in [chapter, page, exercise] {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, Some(LtiErrorCode::TargetNotPublished), "{target}");
    }

    // Publishing again brings back all links but the one to the whole course.
    lti_course_publications::publish(conn, finnish_group, fixture.registration, true)
        .await
        .unwrap();
    for target in [chapter, page, exercise, finnish_page] {
        let refusal = fixture.refusal(conn, target, fixture.registration).await;
        assert_eq!(refusal, None, "{target}");
    }
    let refusal = fixture
        .refusal(conn, course_link, fixture.registration)
        .await;
    assert_eq!(refusal, not_found);
}
