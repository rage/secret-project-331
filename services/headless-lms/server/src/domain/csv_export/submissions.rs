use anyhow::Result;
use bytes::Bytes;

use futures::TryStreamExt;
use headless_lms_models::exercise_task_submissions::{self, AnswerData, AnswerFields};

use async_trait::async_trait;

use crate::domain::csv_export::CsvWriter;

use sqlx::PgConnection;
use std::io::Write;
use tokio::sync::mpsc::UnboundedSender;

use uuid::Uuid;

use crate::prelude::*;

use super::{
    super::authorization::{AuthorizationToken, AuthorizedResponse},
    CSVExportAdapter, CsvExportDataLoader,
};

pub struct ExamSubmissionExportOperation {
    pub exam_id: Uuid,
    pub file_store: web::Data<dyn FileStore>,
    pub app_conf: web::Data<ApplicationConfiguration>,
}

#[async_trait]
impl CsvExportDataLoader for ExamSubmissionExportOperation {
    async fn load_data(
        &self,
        sender: UnboundedSender<Result<AuthorizedResponse<Bytes>, ControllerError>>,
        conn: &mut PgConnection,
        token: AuthorizationToken,
    ) -> anyhow::Result<CSVExportAdapter> {
        export_exam_submissions(
            &mut *conn,
            self.exam_id,
            CSVExportAdapter {
                sender,
                authorization_token: token,
            },
            self.file_store.as_ref(),
            self.app_conf.as_ref(),
        )
        .await
    }
}

/// Writes the exam submissions as csv into the writer
pub async fn export_exam_submissions<W>(
    conn: &mut PgConnection,
    exam_id: Uuid,
    writer: W,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> Result<W>
where
    W: Write + Send + 'static,
{
    let headers = IntoIterator::into_iter([
        "id".to_string(),
        "user_id".to_string(),
        "created_at".to_string(),
        "exercise_id".to_string(),
        "exercise_task_id".to_string(),
        "score_given".to_string(),
        "data_json".to_string(),
        "data_files".to_string(),
    ]);

    let mut stream =
        exercise_task_submissions::stream_exam_submissions(conn, exam_id, file_store, app_conf);

    let writer = CsvWriter::new_with_initialized_headers(writer, headers).await?;
    while let Some(next) = stream.try_next().await? {
        let (data_json, data_files) = answer_columns(next.answer)?;
        let csv_row = vec![
            next.id.to_string(),
            next.user_id.to_string(),
            next.created_at.to_rfc3339(),
            next.exercise_id.to_string(),
            next.exercise_task_id.to_string(),
            next.score_given.unwrap_or(0.0).to_string(),
            data_json,
            data_files,
        ];
        writer.write_record(csv_row);
    }
    let writer = writer.finish().await?;
    Ok(writer)
}

/// The `data_json` and `data_files` columns of one answer, in that order.
///
/// `data_json` holds what it always has: the answer itself for a JSON answer, the plugin's metadata
/// for a file one. The files go in their own column so a file answer does not export as nothing.
fn answer_columns(answer: Option<AnswerData>) -> Result<(String, String)> {
    let fields = AnswerFields::from(answer);
    let data_json = match fields.data_json {
        Some(data) => serde_json::to_string(&data)?,
        None => String::new(),
    };
    let data_files = serde_json::to_string(&fields.data_files.unwrap_or_default())?;
    Ok((data_json, data_files))
}

pub struct CourseSubmissionExportOperation {
    pub course_id: Uuid,
    pub file_store: web::Data<dyn FileStore>,
    pub app_conf: web::Data<ApplicationConfiguration>,
}

#[async_trait]
impl CsvExportDataLoader for CourseSubmissionExportOperation {
    async fn load_data(
        &self,
        sender: UnboundedSender<Result<AuthorizedResponse<Bytes>, ControllerError>>,
        conn: &mut PgConnection,
        token: AuthorizationToken,
    ) -> anyhow::Result<CSVExportAdapter> {
        export_course_exercise_task_submissions(
            &mut *conn,
            self.course_id,
            CSVExportAdapter {
                sender,
                authorization_token: token,
            },
            self.file_store.as_ref(),
            self.app_conf.as_ref(),
        )
        .await
    }
}

/// Writes the course submissions as csv into the writer
pub async fn export_course_exercise_task_submissions<W>(
    conn: &mut PgConnection,
    course_id: Uuid,
    writer: W,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> Result<W>
where
    W: Write + Send + 'static,
{
    let headers = IntoIterator::into_iter([
        "exercise_slide_submission_id".to_string(),
        "exercise_task_submission_id".to_string(),
        "user_id".to_string(),
        "created_at".to_string(),
        "course_id".to_string(),
        "exercise_id".to_string(),
        "exercise_task_id".to_string(),
        "score_given".to_string(),
        "data_json".to_string(),
        "data_files".to_string(),
    ]);

    let mut stream =
        exercise_task_submissions::stream_course_submissions(conn, course_id, file_store, app_conf);

    let writer = CsvWriter::new_with_initialized_headers(writer, headers).await?;
    while let Some(next) = stream.try_next().await? {
        let (data_json, data_files) = answer_columns(next.answer)?;
        let csv_row = vec![
            next.exercise_slide_submission_id.to_string(),
            next.id.to_string(),
            next.user_id.to_string(),
            next.created_at.to_rfc3339(),
            next.course_id
                .map(|o| o.to_string())
                .unwrap_or_else(|| "".to_string()),
            next.exercise_id.to_string(),
            next.exercise_task_id.to_string(),
            next.score_given.unwrap_or(0.0).to_string(),
            data_json,
            data_files,
        ];
        writer.write_record(csv_row);
    }
    let writer = writer.finish().await?;
    Ok(writer)
}

#[cfg(test)]
mod tests {
    use headless_lms_models::{
        course_instance_enrollments::{self, NewCourseInstanceEnrollment},
        exercises,
        library::grading::{self, ExternalScore},
    };

    use super::*;
    use crate::{domain::csv_export::points::export_course_instance_points, test_helper::*};

    fn rows(csv: Vec<u8>) -> Vec<Vec<String>> {
        csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(csv.as_slice())
            .records()
            .map(|record| record.unwrap().iter().map(str::to_string).collect())
            .collect()
    }

    #[tokio::test]
    async fn an_external_tools_score_is_in_the_submissions_and_points() {
        insert_data!(:tx, :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise, slide: _s, :task);
        let conn: &mut PgConnection = tx.as_mut();
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            conn,
            NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        exercises::edit_for_testing(conn, exercise, |it| {
            it.uses_lti_tool = true;
            it.score_maximum = 10;
        })
        .await
        .unwrap();
        let exercise = exercises::get_by_id(conn, exercise).await.unwrap();
        let score = ExternalScore {
            fraction: Some(0.75),
            comment: None,
            raw: serde_json::json!({ "scoreGiven": 3 }),
        };
        grading::lock_state_for_external_score(conn, &exercise, user)
            .await
            .unwrap();
        grading::apply_external_score(conn, &exercise, user, &score)
            .await
            .unwrap();

        let submissions = export_course_exercise_task_submissions(
            conn,
            course,
            Vec::new(),
            &init_file_store(),
            &init_app_conf().unwrap(),
        )
        .await
        .unwrap();
        let submissions = rows(submissions);
        assert_eq!(submissions.len(), 2);
        assert_eq!(submissions[1][2], user.to_string());
        assert_eq!(
            submissions[1][5..],
            [
                exercise.id.to_string(),
                task.to_string(),
                "7.5".to_string(),
                r#"{"scoreGiven":3}"#.to_string(),
                "[]".to_string(),
            ]
        );

        let points = export_course_instance_points(conn, instance.id, Vec::new())
            .await
            .unwrap();
        assert_eq!(
            rows(points),
            [
                vec!["user_id".to_string(), "1".to_string()],
                vec![user.to_string(), "7.5".to_string()],
            ]
        );
    }
}
