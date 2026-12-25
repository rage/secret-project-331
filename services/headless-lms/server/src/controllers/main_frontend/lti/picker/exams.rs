//! Exams in the picker: every one that the account may edit.

use std::collections::HashSet;

use headless_lms_lti::LtiTarget;
use headless_lms_lti::tool::deep_linking::PickedItem;
use models::exams::OrgExam;
use models::lti::lti_exam_publications;

use super::{PickerContext, PickerItem};
use crate::controllers::main_frontend::lti::exam_publications::publish;
use crate::domain::authorization::is_permitted_on_exam;
use crate::prelude::*;

/// For an exam that has no exercises yet.
const DEFAULT_SCORE_MAXIMUM: f64 = 100.0;

/// The exams that the account may edit, published to the platform or not.
pub async fn list(
    conn: &mut PgConnection,
    context: &PickerContext,
) -> Result<Vec<PickerItem>, ControllerError> {
    let published: HashSet<Uuid> =
        lti_exam_publications::get_by_registration(conn, context.registration.id)
            .await?
            .into_iter()
            .map(|publication| publication.exam_id)
            .collect();
    let mut items: Vec<_> = models::exams::get_exams(conn)
        .await?
        .into_values()
        .filter(|exam| may_pick(context, exam))
        .map(|exam| PickerItem {
            target: LtiTarget::Exam(exam.id).to_string(),
            title: exam.name,
            starts_at: exam.starts_at,
            is_published: published.contains(&exam.id),
        })
        .collect();
    items.sort_by_cached_key(|item| {
        (
            !item.is_published,
            item.title.to_lowercase(),
            item.target.clone(),
        )
    });
    Ok(items)
}

/// Publishing here sends scores, like the publish button of the exam's own page.
pub async fn pick(
    conn: &mut PgConnection,
    context: &PickerContext,
    exam_id: Uuid,
    may_publish: bool,
) -> Result<PickedItem, ControllerError> {
    let exam = models::exams::get_organization_exam_with_exam_id(conn, exam_id).await?;
    if !may_pick(context, &exam) {
        return Err(controller_err!(
            Forbidden,
            "You may not edit this exam".to_string()
        ));
    }
    let registration_id = context.registration.id;
    let publication =
        lti_exam_publications::get_by_exam_and_registration(conn, exam_id, registration_id).await?;
    let publication = match publication {
        Some(publication) => publication,
        None if may_publish => {
            publish(conn, context.user_id, exam_id, registration_id, true).await?
        }
        None => {
            return Err(controller_err!(
                Conflict,
                "The exam is not published to the platform".to_string()
            ));
        }
    };
    let score_maximum = if publication.grade_sync {
        Some(points_available(conn, exam_id).await?)
    } else {
        None
    };
    Ok(PickedItem {
        target: LtiTarget::Exam(exam_id),
        title: exam.name,
        score_maximum,
    })
}

fn may_pick(context: &PickerContext, exam: &OrgExam) -> bool {
    is_permitted_on_exam(&context.roles, Act::Edit, exam.id, exam.organization_id)
}

async fn points_available(conn: &mut PgConnection, exam_id: Uuid) -> Result<f64, ControllerError> {
    let exercises = models::exercises::get_exercises_by_exam_id(conn, exam_id).await?;
    let points: i32 = exercises
        .iter()
        .map(|exercise| exercise.score_maximum)
        .sum();
    Ok(if points > 0 {
        f64::from(points)
    } else {
        DEFAULT_SCORE_MAXIMUM
    })
}
