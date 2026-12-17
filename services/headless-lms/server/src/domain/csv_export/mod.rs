pub mod code_giveaway_codes;
pub mod course_instance_export;
pub mod course_research_form_questions_answers_export;
pub mod credit_registrations_export;
pub mod exercise_tasks_export;
pub mod points;
pub mod submissions;
pub mod user_exercise_states_export;
pub mod users_export;

use anyhow::{Context, Result};
use bytes::Bytes;
use csv::Writer;
use futures::{Stream, StreamExt, stream::FuturesUnordered};

use async_trait::async_trait;

use models::course_module_completions::CourseModuleCompletionWithRegistrationInfo;
use serde::Serialize;
use sqlx::PgConnection;
use std::{
    io,
    io::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{sync::mpsc::UnboundedSender, task::JoinHandle};
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::prelude::*;

use super::authorization::{AuthorizationToken, AuthorizedResponse};
/// Convenience struct for creating CSV data.
struct CsvWriter<W: Write> {
    csv_writer: Arc<Mutex<Writer<W>>>,
    handles: FuturesUnordered<JoinHandle<Result<()>>>,
}

impl<W: Write + Send + 'static> CsvWriter<W> {
    /// Creates a new CsvWriter, and also writes the given headers before returning.
    async fn new_with_initialized_headers<I, T>(writer: W, headers: I) -> Result<Self>
    where
        I: IntoIterator<Item = T> + Send + 'static,
        T: AsRef<[u8]>,
    {
        let mut writer = csv::WriterBuilder::new()
            .has_headers(false)
            .from_writer(writer);

        // write headers first
        let writer = tokio::task::spawn_blocking(move || {
            writer
                .write_record(headers)
                .context("Failed to write headers")?;
            Result::<_, anyhow::Error>::Ok(writer)
        })
        .await??;

        Ok(Self {
            csv_writer: Arc::new(Mutex::new(writer)),
            handles: FuturesUnordered::new(),
        })
    }

    /// Spawns a task that writes a single CSV record
    fn write_record<I, T>(&self, csv_row: I)
    where
        I: IntoIterator<Item = T> + Send + 'static,
        T: AsRef<[u8]>,
    {
        let writer = self.csv_writer.clone();
        let handle = tokio::task::spawn_blocking(move || {
            let csv_row: Vec<Vec<u8>> = csv_row
                .into_iter()
                .map(|cell| neutralize_formula(cell.as_ref()))
                .collect();
            writer
                .lock()
                .map_err(|_| anyhow::anyhow!("Failed to lock mutex"))?
                .write_record(csv_row)
                .context("Failed to serialize points")
        });
        self.handles.push(handle);
    }

    /// Waits for handles to finish, flushes the writer and extracts the inner writer.
    /// Should always be called before dropping the writer to make sure writing the CSV finishes properly.
    async fn finish(mut self) -> Result<W> {
        // ensure every task is finished before the writer is extracted
        while let Some(handle) = self.handles.next().await {
            handle??;
        }

        let writer = tokio::task::spawn_blocking(move || {
            let _ = &self;
            Arc::try_unwrap(self.csv_writer)
                .map_err(|_| anyhow::anyhow!("Failed to extract inner writer from arc"))?
                .into_inner()
                .map_err(|e| anyhow::anyhow!("Failed to extract inner writer from mutex: {}", e))?
                .into_inner()
                .map_err(|e| {
                    anyhow::anyhow!("Failed to extract inner writer from CSV writer: {}", e)
                })
        })
        .await??;
        Ok(writer)
    }
}

/// Prefixes a cell that a spreadsheet would run as a formula with `'`, so text students control
/// (names, answers) can't execute when a teacher opens the export. Numbers like `-1` stay as is.
pub(crate) fn neutralize_formula(cell: &[u8]) -> Vec<u8> {
    let starts_formula = match cell.first() {
        Some(b'=' | b'@' | b'\t' | b'\r' | b'\n') => true,
        Some(b'+' | b'-') => {
            cell.len() > 1
                && std::str::from_utf8(cell)
                    .map(|text| text.trim().parse::<f64>().is_err())
                    .unwrap_or(true)
        }
        _ => false,
    };
    if starts_formula {
        [b"'".as_slice(), cell].concat()
    } else {
        cell.to_vec()
    }
}

/**
 * For csv export. Return the grade as a number if there is a numeric grade. If the grade is not numeric, returns pass/fail/
 * If course module has not been completed yet, returns "-".
 */
fn course_module_completion_info_to_grade_string(
    input: Option<&CourseModuleCompletionWithRegistrationInfo>,
) -> String {
    let grade_string = input.map(|info| {
        if let Some(grade) = info.grade {
            return grade.to_string();
        }
        if info.passed {
            return "pass".to_string();
        };
        "fail".to_string()
    });
    if let Some(grade_string) = grade_string {
        if let Some(info) = input
            && !info.prerequisite_modules_completed
        {
            return format!("{grade_string}*");
        }
        return grade_string;
    }
    "-".to_string()
}

pub struct CSVExportAdapter {
    pub sender: UnboundedSender<ControllerResult<Bytes>>,
    pub authorization_token: AuthorizationToken,
}
impl Write for CSVExportAdapter {
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }

    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let bytes = Bytes::copy_from_slice(buf);
        let token = self.authorization_token;
        self.sender
            .send(token.authorized_ok(bytes))
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(buf.len())
    }
}

/** Without this one, actix cannot stream our authorized streams as responses

```ignore
HttpResponse::Ok()
    .append_header((
        "Content-Disposition",
        format!(
            "attachment; filename=\"Exam: {} - Submissions {}.csv\"",
            exam.name,
            Utc::now().format("%Y-%m-%d")
        ),
    ))
    .streaming(make_authorized_streamable(UnboundedReceiverStream::new(
        receiver,
    ))),
```
*/
pub fn make_authorized_streamable(
    stream: impl Stream<Item = Result<AuthorizedResponse<bytes::Bytes>, ControllerError>>,
) -> impl Stream<Item = Result<bytes::Bytes, ControllerError>> {
    stream.map(|item| item.map(|item2| item2.data))
}

/**
  For streaming arrays of json objects.
*/
pub fn serializable_sqlx_result_stream_to_json_stream(
    stream: impl Stream<Item = sqlx::Result<impl Serialize>>,
) -> impl Stream<Item = Result<bytes::Bytes, ControllerError>> {
    // The opening bracket rides along with the first item, so the terminator has to know whether
    // one was ever emitted; without this an empty stream would answer with a bare `]`.
    let emitted_any_item = Arc::new(AtomicBool::new(false));
    let mark_emitted = Arc::clone(&emitted_any_item);
    let res_stream = stream.enumerate().map(move |(n, item)| {
        mark_emitted.store(true, Ordering::Relaxed);
        item.map(|item2| {
            match serde_json::to_vec(&item2) {
                Ok(mut v) => {
                    // Only item index available, we don't know the length of the stream
                    if n == 0 {
                        // Start of array character to the beginning of the stream
                        v.insert(0, b'[');
                    } else {
                        // Separator character before every item excluding the first item
                        v.insert(0, b',');
                    }
                    Bytes::from(v)
                }
                Err(e) => {
                    // Since we're already streaming a response, we have no way to change the status code of the response anymore.
                    // Our best option at this point is to write the error to the response, hopefully causing the response to be invalid json.
                    error!("Failed to serialize item: {}", e);
                    Bytes::from(format!(
                        "Streaming error: Failed to serialize item. Details: {:?}",
                        e
                    ))
                }
            }
        })
        .map_err(|original_error| {
            ControllerError::new(
                ControllerErrorType::InternalServerError,
                original_error.to_string(),
                Some(original_error.into()),
            )
        })
    });
    // Chaining the end of the json array character here because in the previous map we don't know the length of the stream
    res_stream.chain(futures::stream::once(async move {
        Ok(Bytes::from_static(
            if emitted_any_item.load(Ordering::Relaxed) {
                b"]"
            } else {
                b"[]"
            },
        ))
    }))
}

#[async_trait]
pub trait CsvExportDataLoader {
    async fn load_data(
        &self,
        sender: UnboundedSender<Result<AuthorizedResponse<Bytes>, ControllerError>>,
        conn: &mut PgConnection,
        token: AuthorizationToken,
    ) -> anyhow::Result<CSVExportAdapter>;
}

pub async fn general_export(
    pool: web::Data<PgPool>,
    content_disposition: &str,
    data_loader: impl CsvExportDataLoader + std::marker::Send + 'static,
    token: AuthorizationToken,
) -> ControllerResult<HttpResponse> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<ControllerResult<Bytes>>();
    // spawn handle that writes the csv row by row into the sender
    let mut handle_conn = pool.acquire().await?;
    let _handle = tokio::spawn(async move {
        let res = async move {
            // A statement runs until its last row is streamed, which takes as long as the client.
            let mut tx =
                models::statement_timeout::begin_with_statement_timeout(&mut handle_conn, None)
                    .await?;
            data_loader.load_data(sender, &mut tx, token).await?;
            tx.commit().await?;
            anyhow::Ok(())
        }
        .await;
        if let Err(err) = res {
            tracing::error!("Failed to export: {}", err);
        }
    });

    // return response that streams data from the receiver
    token.authorized_ok(
        HttpResponse::Ok()
            .append_header(("Content-Disposition", content_disposition))
            .streaming(make_authorized_streamable(UnboundedReceiverStream::new(
                receiver,
            ))),
    )
}

#[cfg(test)]
mod neutralize_formula_test {
    use super::neutralize_formula;

    #[test]
    fn prefixes_cells_a_spreadsheet_would_run() {
        for cell in [
            "=HYPERLINK(\"x\")",
            "+cmd|' /C calc'!A0",
            "-2+3+cmd",
            "@SUM(A1)",
            "\tx",
            "\n=1+1",
        ] {
            assert_eq!(
                neutralize_formula(cell.as_bytes()),
                format!("'{cell}").into_bytes()
            );
        }
    }

    #[test]
    fn leaves_numbers_and_plain_text_alone() {
        for cell in ["-1", "+3.5", "-", "Alice", "", "5"] {
            assert_eq!(neutralize_formula(cell.as_bytes()), cell.as_bytes());
        }
    }
}

#[cfg(test)]
mod test {
    use std::{collections::HashMap, io::Cursor};

    use headless_lms_models::{
        course_instance_enrollments, exercise_slides,
        exercise_task_gradings::ExerciseTaskGradingResult,
        exercise_tasks::{self, NewExerciseTask},
        exercises::{self, GradingProgress},
        library::grading::{
            GradingPolicy, StudentExerciseSlideSubmission, StudentExerciseTaskSubmission,
        },
        user_exercise_states,
        user_exercise_states::ExerciseWithUserState,
        users,
    };
    use models::chapters::{self, NewChapter};
    use serde_json::Value;

    use super::*;
    use crate::{
        domain::{
            csv_export::points::export_course_instance_points,
            models_requests::{self, JwtKey},
        },
        test_helper::*,
    };

    #[actix_web::test]
    async fn exports() {
        insert_data!(:tx, :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise, :slide, :task);

        let u2 = users::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            "second@example.com",
            None,
            None,
        )
        .await
        .unwrap();

        course_instance_enrollments::insert(tx.as_mut(), user, course, instance.id)
            .await
            .unwrap();
        course_instance_enrollments::insert(tx.as_mut(), u2, course, instance.id)
            .await
            .unwrap();

        let c2 = chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &NewChapter {
                name: "".to_string(),
                color: Some("#065853".to_string()),
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        let e2 = exercises::insert(tx.as_mut(), PKeyPolicy::Generate, course, "", page, c2, 0)
            .await
            .unwrap();
        let s2 = exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, e2, 0)
            .await
            .unwrap();
        let et2 = exercise_tasks::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            NewExerciseTask {
                exercise_slide_id: s2,
                exercise_type: "".to_string(),
                assignment: vec![],
                public_spec: Some(Value::Null),
                private_spec: Some(Value::Null),
                model_solution_spec: Some(Value::Null),
                order_number: 1,
            },
        )
        .await
        .unwrap();

        let e3 = exercises::insert(tx.as_mut(), PKeyPolicy::Generate, course, "", page, c2, 1)
            .await
            .unwrap();
        let s3 = exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, e3, 0)
            .await
            .unwrap();
        let et3 = exercise_tasks::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            NewExerciseTask {
                exercise_slide_id: s3,
                exercise_type: "".to_string(),
                assignment: vec![],
                public_spec: Some(Value::Null),
                private_spec: Some(Value::Null),
                model_solution_spec: Some(Value::Null),
                order_number: 2,
            },
        )
        .await
        .unwrap();
        submit_and_grade(tx.as_mut(), exercise, slide, task, user, course, 12.34).await;
        submit_and_grade(tx.as_mut(), e2, s2, et2, user, course, 23.45).await;
        submit_and_grade(tx.as_mut(), e2, s2, et2, u2, course, 34.56).await;
        submit_and_grade(tx.as_mut(), e3, s3, et3, u2, course, 45.67).await;

        let buf = vec![];
        let buf = export_course_instance_points(tx.as_mut(), instance.id, buf)
            .await
            .unwrap();
        let buf = Cursor::new(buf);

        let mut reader = csv::Reader::from_reader(buf);
        let mut count = 0;
        for record in reader.records() {
            count += 1;
            let record = record.unwrap();
            println!("{}", record.as_slice());
            let user_id = Uuid::parse_str(&record[0]).unwrap();
            let first = record[1].parse::<f32>().unwrap();
            let second = record[2].parse::<f32>().unwrap();
            if user_id == user {
                assert!((first - 0.1234).abs() < 0.1 && (second - 0.2345).abs() < 0.1);
            } else if user_id == u2 {
                assert!((first - 0.0).abs() < 0.1 && (second - 0.8023).abs() < 0.1);
            } else {
                panic!("unexpected user id");
            }
        }
        assert_eq!(count, 2)
    }

    #[actix_web::test]
    async fn exercise_tasks_export_names_each_exercises_number() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, :chapter, :page, exercise: _exercise, slide: _slide, task: _task);
        let second = exercises::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            course,
            "",
            page,
            chapter,
            1,
        )
        .await
        .unwrap();
        let second_slide = exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, second, 0)
            .await
            .unwrap();
        exercise_tasks::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            NewExerciseTask {
                exercise_slide_id: second_slide,
                exercise_type: "".to_string(),
                assignment: vec![],
                public_spec: Some(Value::Null),
                private_spec: Some(Value::Null),
                model_solution_spec: Some(Value::Null),
                order_number: 0,
            },
        )
        .await
        .unwrap();

        let numbers_by_name = |buf: Vec<u8>| {
            let mut reader = csv::Reader::from_reader(Cursor::new(buf));
            let headers = reader.headers().unwrap().clone();
            let column = headers.iter().position(|h| h == "exercise_number").unwrap();
            let mut numbers: Vec<String> = reader
                .records()
                .map(|record| record.unwrap()[column].to_string())
                .collect();
            numbers.sort();
            numbers
        };
        let buf = exercise_tasks_export::export_course_exercise_tasks(tx.as_mut(), course, vec![])
            .await
            .unwrap();
        assert_eq!(numbers_by_name(buf), vec!["1.1", "1.2"]);

        sqlx::query("UPDATE courses SET exercise_numbering = 'off' WHERE id = $1")
            .bind(course)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let buf = exercise_tasks_export::export_course_exercise_tasks(tx.as_mut(), course, vec![])
            .await
            .unwrap();
        assert_eq!(numbers_by_name(buf), vec!["", ""]);
    }

    async fn submit_and_grade(
        tx: &mut PgConnection,
        ex: Uuid,
        ex_slide: Uuid,
        et: Uuid,
        u: Uuid,
        course_id: Uuid,
        score_given: f32,
    ) {
        let exercise = exercises::get_by_id(tx, ex).await.unwrap();
        user_exercise_states::get_or_create_user_exercise_state(tx, u, ex, Some(course_id), None)
            .await
            .unwrap();
        user_exercise_states::upsert_selected_exercise_slide_id(
            tx,
            u,
            ex,
            Some(course_id),
            None,
            Some(ex_slide),
        )
        .await
        .unwrap();
        let user_exercise_state = user_exercise_states::get_or_create_user_exercise_state(
            tx,
            u,
            ex,
            Some(course_id),
            None,
        )
        .await
        .unwrap();
        let mut exercise_with_user_state =
            ExerciseWithUserState::new(exercise, user_exercise_state).unwrap();
        let jwt_key = Arc::new(JwtKey::test_key());
        let app_conf = crate::test_helper::init_app_conf().expect("app conf");
        headless_lms_models::library::grading::grade_user_submission(
            tx,
            &mut exercise_with_user_state,
            &StudentExerciseSlideSubmission {
                exercise_slide_id: ex_slide,
                exercise_task_submissions: vec![StudentExerciseTaskSubmission::json(
                    et,
                    Value::Null,
                )],
            },
            GradingPolicy::Fixed(HashMap::from([(
                et,
                ExerciseTaskGradingResult {
                    feedback_json: None,
                    feedback_text: None,
                    grading_progress: GradingProgress::FullyGraded,
                    score_given,
                    score_maximum: 100,
                    set_user_variables: Some(HashMap::new()),
                },
            )])),
            models_requests::fetch_service_info,
            models_requests::make_grading_request_sender(jwt_key, app_conf.base_url.clone()),
            &crate::test_helper::init_file_store(),
            &app_conf,
        )
        .await
        .unwrap();
    }
}
