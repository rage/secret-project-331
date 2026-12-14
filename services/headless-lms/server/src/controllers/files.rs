/*!
Handlers for HTTP requests to `/api/v0/files`.

*/
use super::helpers::file_uploading;
use crate::domain::answer_proof::{AnswerProofHeader, AnswerProofs, HardLimit, UploadProof};
use crate::domain::models_requests::{
    AnswerArchiveFile, AnswerArchiveFormat, AnswerArchiveRequest, DownloadClaim, JwtKey,
};
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
pub use crate::domain::{authorization::AuthorizationToken, models_requests::UploadClaim};
use crate::prelude::*;
use actix_files::NamedFile;
use headless_lms_base::jwt::claimed_file_url;
use headless_lms_utils::file_store::attachment_content_disposition;
use std::path::{Component, Path};
use std::sync::LazyLock;
use std::time::Duration;
use tokio::fs::read;
use utoipa::{IntoParams, OpenApi, PartialSchema, ToSchema};

/// OpenAPI-only representation of an arbitrary multipart binary part.
struct ExerciseUploadBinary;

impl PartialSchema for ExerciseUploadBinary {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .format(Some(utoipa::openapi::SchemaFormat::KnownFormat(
                utoipa::openapi::KnownFormat::Binary,
            )))
            .into()
    }
}

impl ToSchema for ExerciseUploadBinary {}

#[derive(OpenApi)]
#[openapi(paths(upload_from_exercise_service, upload_answer_files))]
pub(crate) struct FilesApiDoc;

/// The upload routes the CMS may call. Only the unbound slug route belongs here: files a teacher
/// attaches in the exercise editor are referenced from a spec, which never produces an
/// `exercise_task_submission_files` row, so an answer-upload binding would have them reaped.
#[derive(OpenApi)]
#[openapi(paths(upload_from_exercise_service))]
pub(crate) struct CmsFilesApiDoc;
#[derive(Debug, Deserialize)]
struct FileQuery {
    /// Present when the browser should save the file instead of displaying it.
    download: Option<String>,
    /// The name to save the file as, such as the one a teacher typed into a file block.
    name: Option<String>,
}

/// `requested_name`, else the uploaded file's original name, always ending in the file's extension
/// so the saved file still opens in the right program. The extension comes from the storage path,
/// or from `stored_name` for paths stored without one.
fn download_file_name(
    requested_name: Option<&str>,
    stored_name: Option<&str>,
    path: &Path,
) -> String {
    let stem_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = [requested_name, stored_name]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or(&stem_name);
    let extension = path
        .extension()
        .or_else(|| stored_name.and_then(|stored_name| Path::new(stored_name).extension()))
        .map(|extension| extension.to_string_lossy());
    match extension {
        Some(extension)
            if !name
                .to_lowercase()
                .ends_with(&format!(".{}", extension.to_lowercase())) =>
        {
            format!("{name}.{extension}")
        }
        _ => name.to_string(),
    }
}

/**

GET `/api/v0/files/\*` Redirects the request to a file storage service.

This is meant for redirecting requests to appropriate storage services.
This approach decouples the storage mechanism from the urls.
Redirection is done with HTTP status 302 Found and it has a max
age of 5 minutes.

Redirects to local file handler in development and to a service in production.
With `?download=1`, the file is served as an attachment under its original name.


# Example

`GET /api/v0/files/organizations/1b89e57e-8b57-42f2-9fed-c7a6736e3eec/courses/d86cf910-4d26-40e9-8c9c-1cc35294fdbb/images/nNQbVax81fH4SLCXuQ9NrOWtqfHT6x.jpg`

Response headers:
```text
< HTTP/1.1 302 Found
< Date: Mon, 26 Apr 2021 10:38:09 GMT
< Content-Length: 0
< Connection: keep-alive
< cache-control: max-age=300, private
< location: /api/v0/files/uploads/organizations/1b89e57e-8b57-42f2-9fed-c7a6736e3eec/courses/d86cf910-4d26-40e9-8c9c-1cc35294fdbb/images/nNQbVax81fH4SLCXuQ9NrOWtqfHT6x.jpg
```

*/
#[instrument(skip_all)]
#[allow(clippy::async_yields_async)]
async fn redirect_to_storage_service(
    tail: web::Path<String>,
    query: web::Query<FileQuery>,
    pool: web::Data<PgPool>,
    file_store: web::Data<dyn FileStore>,
) -> HttpResponse {
    let inner = tail.into_inner();
    let tail_path = Path::new(&inner);

    let url = if query.download.is_some() {
        let stored_name = match pool.acquire().await {
            Ok(mut conn) => models::file_uploads::get_details_by_path(&mut conn, &inner)
                .await
                .ok()
                .map(|details| details.name),
            Err(_) => None,
        };
        let file_name =
            download_file_name(query.name.as_deref(), stored_name.as_deref(), tail_path);
        file_store
            .get_direct_attachment_download_url(tail_path, &file_name)
            .await
    } else {
        file_store.get_direct_download_url(tail_path).await
    };
    match url {
        Ok(url) => HttpResponse::Found()
            .append_header(("location", url))
            .append_header(("cache-control", "max-age=300, private"))
            .finish(),
        Err(e) => {
            error!("Could not get file {:?}", e);
            // The file may still arrive: start_file_upload hands out its URL before the upload.
            HttpResponse::NotFound()
                .append_header(("cache-control", "no-store"))
                .finish()
        }
    }
}

/**
GET `/api/v0/files/uploads/\*`
Serve local uploaded file, mostly for development.

# Example

`GET /api/v0/files/uploads/organizations/1b89e57e-8b57-42f2-9fed-c7a6736e3eec/courses/d86cf910-4d26-40e9-8c9c-1cc35294fdbb/images/nNQbVax81fH4SLCXuQ9NrOWtqfHT6x.jpg`

Result:

The file.
*/
#[instrument(skip_all)]
async fn serve_upload(
    req: HttpRequest,
    query: web::Query<FileQuery>,
    pool: web::Data<PgPool>,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;

    // TODO: replace this whole function with the actix_files::Files service once it works with the used actix version.
    let base_folder = Path::new("uploads");
    let relative_path = req.match_info().query("tail");
    let requested_path = Path::new(relative_path);
    if requested_path.is_absolute()
        || requested_path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(controller_err!(
            BadRequest,
            "Invalid upload path".to_string()
        ));
    }

    let base_folder = base_folder
        .canonicalize()
        .map_err(|_e| controller_err!(NotFound, "File not found".to_string()))?;
    let path = base_folder
        .join(requested_path)
        .canonicalize()
        .map_err(|_e| controller_err!(NotFound, "File not found".to_string()))?;
    if !path.starts_with(&base_folder) {
        return Err(controller_err!(
            BadRequest,
            "Invalid upload path".to_string()
        ));
    }

    let named_file = NamedFile::open(path).map_err(|_e| {
        ControllerError::new(
            ControllerErrorType::NotFound,
            "File not found".to_string(),
            None,
        )
    })?;
    let path = named_file.path();
    let contents = read(path).await.map_err(|_e| {
        ControllerError::new(
            ControllerErrorType::InternalServerError,
            "Could not read file".to_string(),
            None,
        )
    })?;

    let details = models::file_uploads::get_details_by_path(&mut conn, relative_path)
        .await
        .optional()?;
    // Files seeded straight onto disk have no upload row.
    let mime_type = details.as_ref().map(|d| d.mime.clone()).or_else(|| {
        let extension = path.extension()?.to_string_lossy().to_string();
        let mime_type = match extension.as_str() {
            "jpg" => "image/jpg",
            "png" => "image/png",
            "svg" => "image/svg+xml",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "pdf" => "application/pdf",
            _ => return None,
        };
        Some(mime_type.to_string())
    });
    let mut response = HttpResponse::Ok();
    if let Some(m) = mime_type {
        response.append_header(("content-type", m));
    }
    let stored_name = details.as_ref().map(|details| details.name.as_str());
    if query.download.is_some() {
        let file_name = download_file_name(query.name.as_deref(), stored_name, path);
        response.append_header((
            "Content-Disposition",
            attachment_content_disposition(&file_name),
        ));
    } else if let Some(stored_name) = stored_name {
        response.append_header((
            "Content-Disposition",
            format!("filename=\"{}\"", stored_name),
        ));
    }

    // this endpoint is only used for development
    let token = skip_authorize();
    token.authorized_ok(response.body(contents))
}

/**
POST `/api/v0/files/:exercise_service_slug`
Used to upload data from exercise service iframes.

# Returns
An ordered list of host-assigned file ids and stored URLs.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/{exercise_service_slug}",
    operation_id = "uploadFilesFromExerciseService",
    tag = "files",
    params(
        ("exercise_service_slug" = String, Path, description = "Exercise service slug")
    ),
    request_body(
        content = inline(std::collections::HashMap<String, ExerciseUploadBinary>),
        content_type = "multipart/form-data"
    ),
    responses(
        (status = 200, description = "Uploaded files", body = [file_uploading::ExerciseServiceUploadResultEntry])
    )
)]

async fn upload_from_exercise_service(
    pool: web::Data<PgPool>,
    exercise_service_slug: web::Path<String>,
    payload: Multipart,
    file_store: web::Data<dyn FileStore>,
    user: Option<AuthUser>,
    upload_claim: Result<UploadClaim, ControllerError>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<Vec<file_uploading::ExerciseServiceUploadResultEntry>>> {
    let mut conn = pool.acquire().await?;
    // accessed from exercise services, can't authenticate using login,
    // the upload claim is used to verify requests instead
    let token = skip_authorize();

    // the playground uses the special "playground" slug to upload temporary files
    if exercise_service_slug.as_str() != "playground" {
        // non-playground uploads require a valid upload claim or user
        match (&upload_claim, &user) {
            (Ok(upload_claim), _) => {
                if upload_claim.exercise_service_slug() != exercise_service_slug.as_ref() {
                    // upload claim's exercise type doesn't match the upload url
                    return Err(ControllerError::new(
                        ControllerErrorType::BadRequest,
                        "Exercise service slug did not match upload claim".to_string(),
                        None,
                    ));
                }
            }
            (_, Some(_user)) => {
                // TODO: for now, all users are allowed to upload files
                // The slug names the storage folder, so it must be a registered service.
                models::exercise_services::get_exercise_service_by_exercise_type(
                    &mut conn,
                    exercise_service_slug.as_str(),
                )
                .await?;
            }
            (Err(_), None) => {
                return Err(ControllerError::new(
                    ControllerErrorType::BadRequest,
                    "Not logged in or missing upload claim".to_string(),
                    None,
                ));
            }
        }
    }

    let mut cleanup = file_uploading::UploadCleanup::new(file_store.clone());
    let uploaded_files = match file_uploading::process_exercise_service_upload(
        &mut conn,
        exercise_service_slug.as_str(),
        payload,
        file_store.as_ref(),
        &mut cleanup.uploaded_paths,
        user.map(|user| user.id),
        &app_conf,
    )
    .await
    {
        Ok(uploads) => uploads.into_iter().map(|upload| upload.entry).collect(),
        Err(outer_err) => {
            cleanup.clean_up().await;
            return Err(outer_err);
        }
    };
    cleanup.disarm();

    token.authorized_ok(web::Json(uploaded_files))
}

/**
POST `/api/v0/files/answer-uploads/:exercise_task_id`
Used to upload the files a student is attaching to an answer for the given exercise task.

Unlike `POST /api/v0/files/:exercise_service_slug` this binds every stored file to the uploader and
the task's exercise, which is what lets a later submission verify that the answer only names files
the submitter uploaded for that exercise.

Refused once the student could no longer submit, past the deadline or out of tries, unless
`?for=snapshot`: files only a paste will name, which needs the course material open and an
enrollment that once existed, but no deadline or try left.

Needs a solved answer challenge in `X-Answer-Proof`, from
`GET /api/v0/course-material/exercises/:exercise_id/answer-challenge`. The files can be named only
by the answer that spends that challenge, or by any answer once it has been spent or has expired.

# Returns
An ordered list of `file_uploads` ids and stored URLs, in the order the parts were sent.
*/
#[instrument(skip_all, fields(exercise_task_id = ?exercise_task_id))]
#[utoipa::path(
    post,
    path = "/answer-uploads/{exercise_task_id}",
    operation_id = "uploadFilesForExerciseAnswer",
    tag = "files",
    params(
        ("exercise_task_id" = Uuid, Path, description = "Exercise task the files are attached to"),
        AnswerUploadQuery,
        ("X-Answer-Proof" = Option<String>, Header, description = "A solved answer challenge for the task's exercise; required outside test mode")
    ),
    request_body(
        content = inline(std::collections::HashMap<String, ExerciseUploadBinary>),
        content_type = "multipart/form-data"
    ),
    responses(
        (status = 200, description = "Uploaded files", body = [file_uploading::ExerciseServiceUploadResultEntry]),
        (status = 401, description = "No user is signed in", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The exercise is not open to the user", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No such exercise task, or `?for=snapshot` for an exam exercise", body = crate::domain::error::ApiErrorResponse),
        (status = 422, description = "The user is not enrolled (`not_enrolled`), without `?for=snapshot` the deadline has passed (`deadline_passed`) or the slide is out of tries (`out_of_tries`), or the challenge solution is missing (`answer_proof_missing`) or not accepted (`answer_proof_invalid`)", body = crate::domain::error::ApiErrorResponse),
        (status = 429, description = "The user has uploaded too many files recently (message_key `rate_limited`)", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[allow(clippy::too_many_arguments)]
async fn upload_answer_files(
    pool: web::Data<PgPool>,
    proofs: web::Data<AnswerProofs>,
    proof_header: AnswerProofHeader,
    exercise_task_id: web::Path<Uuid>,
    query: web::Query<AnswerUploadQuery>,
    payload: Multipart,
    file_store: web::Data<dyn FileStore>,
    user: AuthUser,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<Vec<file_uploading::ExerciseServiceUploadResultEntry>>> {
    let mut conn = pool.acquire().await?;
    let slide = models::exercise_slides::get_exercise_slide_by_exercise_task_id(
        &mut conn,
        *exercise_task_id,
    )
    .await?
    .ok_or_else(|| controller_err!(NotFound, "Exercise task not found".to_string()))?;
    let token = authorize(
        &mut conn,
        Act::View,
        Some(user.id),
        Res::ExerciseTask(*exercise_task_id),
    )
    .await?;
    let exercise = models::exercises::get_by_id(&mut conn, slide.exercise_id).await?;
    // `Act::View` on an exercise task falls through to the organization check, which grants every
    // logged in user, so the right to answer this particular task has to be established here.
    if query.r#for == Some(AnswerUploadFor::Snapshot) {
        domain::exercise_services::answer_snapshots::authorize_snapshotting(
            &mut conn, user.id, &exercise,
        )
        .await?;
    } else {
        domain::exercises::verify_user_can_answer_exercise_slide(
            &mut conn, user.id, &exercise, slide.id,
        )
        .await?;
    }
    let upload_proof = proofs
        .verify_for_upload(&mut conn, user.id, exercise.id, proof_header.as_deref())
        .await?;
    proofs.enforce_limit(&ANSWER_UPLOAD_LIMIT, user.id).await?;

    let mut cleanup = file_uploading::UploadCleanup::new(file_store.clone());
    let stored = store_answer_uploads(
        &mut conn,
        &file_uploading::AnswerUploadDestination {
            owner: CourseOrExamId::from_course_and_exam_ids(exercise.course_id, exercise.exam_id)?,
            exercise_id: slide.exercise_id,
            user_id: user.id,
        },
        upload_proof.as_ref(),
        payload,
        file_store.as_ref(),
        &mut cleanup.uploaded_paths,
        &app_conf,
    )
    .await;
    let uploads = match stored {
        Ok(uploads) => uploads,
        Err(error) => {
            cleanup.clean_up().await;
            return Err(error);
        }
    };
    cleanup.disarm();

    let entries = uploads.into_iter().map(|upload| upload.entry).collect();
    token.authorized_ok(web::Json(entries))
}

/// What uploaded answer files will be named in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum AnswerUploadFor {
    Submission,
    Snapshot,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct AnswerUploadQuery {
    /// `snapshot` for files only a paste will name; absent means a submission's.
    #[param(inline)]
    r#for: Option<AnswerUploadFor>,
}

/// The download claim as it rides in the URL the host puts in a grading request.
#[derive(Debug, Deserialize)]
struct DownloadClaimQuery {
    #[serde(rename = "download-claim")]
    download_claim: String,
}

/**
GET `/api/v0/files/claimed/:file_upload_id?download-claim=:jwt`
Redirects to one host-stored file, authorized by a claim naming that file.

Used by exercise services grading a file-typed answer and by plugin iframes reading one: the claim,
not a session, is the authorization, and it names a single file so a service cannot reach any other
one. Links people are shown use `/answers` instead, as the claim expires within the hour. The stored
name is not sent: peer reviewers get these URLs, and the name often identifies the submitter.
*/
#[instrument(skip_all, fields(file_upload_id = ?file_upload_id))]
async fn redirect_claimed_file(
    file_upload_id: web::Path<Uuid>,
    query: web::Query<DownloadClaimQuery>,
    pool: web::Data<PgPool>,
    file_store: web::Data<dyn FileStore>,
    jwt_key: web::Data<JwtKey>,
) -> ControllerResult<HttpResponse> {
    // accessed from exercise services, which cannot authenticate using login
    let token = skip_authorize();
    let claim = DownloadClaim::validate(&query.download_claim, &jwt_key)
        .map_err(|err| controller_err!(BadRequest, format!("Invalid jwt key: {err}"), err))?;
    if claim.file_upload_id() != *file_upload_id {
        return Err(controller_err!(
            BadRequest,
            "Download claim does not match the requested file".to_string()
        ));
    }

    let mut conn = pool.acquire().await?;
    let file = models::file_uploads::get_many(&mut conn, &[*file_upload_id])
        .await?
        .pop()
        .ok_or_else(|| controller_err!(NotFound, "File not found".to_string()))?;
    let url = file_store
        .get_direct_download_url(Path::new(&file.path))
        .await
        .map_err(|err| controller_err!(NotFound, "File not found".to_string(), err))?;

    token.authorized_ok(
        HttpResponse::Found()
            .append_header(("location", url))
            .append_header(("cache-control", "max-age=300, private"))
            .finish(),
    )
}

/// How the viewer asks for an answer file beyond their own session.
#[derive(Debug, Deserialize)]
struct AnswerFileQuery {
    /// The token of a share link that shows the answer.
    share: Option<Uuid>,
    /// The archive format to download in; the stored file's own when absent.
    format: Option<AnswerArchiveFormat>,
    #[serde(default, deserialize_with = "deserialize_flag")]
    include_template: bool,
}

/// A query flag: `1` or `true` sets it, `0` or `false` clears it.
fn deserialize_flag<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match String::deserialize(deserializer)?.as_str() {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        other => Err(serde::de::Error::invalid_value(
            serde::de::Unexpected::Str(other),
            &"1, true, 0 or false",
        )),
    }
}

/// Answer uploads per user; a challenge stays usable for uploads until an answer spends it, so the
/// proof alone does not bound them. Sized for a browser editor that uploads the answer after every
/// pause in typing.
const ANSWER_UPLOAD_LIMIT: HardLimit = HardLimit {
    name: "answer-upload",
    windows: &[
        (Duration::from_secs(60), 80),
        (Duration::from_secs(60 * 60), 1500),
    ],
};

/// Repacked answer downloads per user. Each holds one of the exercise service's few repacking
/// slots for up to its timeout.
static ANSWER_ARCHIVE_LIMITS: LazyLock<EndpointLimiters> = LazyLock::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_minute: Some(10),
        ..Default::default()
    })
});

/**
GET `/api/v0/files/answers/:file_upload_id[?share=:token][&format=zip|tar.zst][&include_template=1]`
Redirects to one answer file as an attachment under its stored name.

The lasting link people are shown: unlike `/claimed`, nothing in it expires, so access is checked on
every request. The student who sent the answer and the exercise's staff may download it, and so may
anyone a share link of the answer lets see it.

Asking for another archive format than the stored one, or for the exercise template merged in, has
the answer's exercise service repack the file, and serves the result instead of redirecting. Those
requests are rate limited per user and 404 when the service offers no repacking.
*/
#[instrument(skip_all, fields(file_upload_id = ?file_upload_id))]
async fn redirect_answer_file(
    file_upload_id: web::Path<Uuid>,
    query: web::Query<AnswerFileQuery>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
    jwt_key: web::Data<JwtKey>,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let viewer = user.map(|u| u.id);
    let (token, holder) =
        authorize_answer_file_download(&mut conn, viewer, *file_upload_id, query.share).await?;
    let file = models::file_uploads::get_many(&mut conn, &[*file_upload_id])
        .await?
        .pop()
        .ok_or_else(|| controller_err!(NotFound, "File not found".to_string()))?;
    let stored_format = AnswerArchiveFormat::of_file_name(&file.name);
    let format = query.format.or(stored_format);
    if query.include_template || format != stored_format {
        let (Some(viewer), Some(format)) = (viewer, format) else {
            return Err(controller_err!(
                BadRequest,
                "Name the archive format to download the answer in.".to_string()
            ));
        };
        if let Err(retry_after) = ANSWER_ARCHIVE_LIMITS.check_key(viewer.to_string()) {
            return Err(ControllerError::new(
                ControllerErrorType::TooManyRequests(Some(retry_after)),
                "Too many repacked downloads, try again in a minute.".to_string(),
                None,
            ));
        }
        let (url, request) = answer_archive_request(
            &mut conn,
            &file,
            holder.exercise_task_id,
            format,
            query.include_template,
            &app_conf.base_url,
            &jwt_key,
        )
        .await?;
        // Repacking can take half a minute; the pool needs the connection back meanwhile.
        drop(conn);
        let repacked = crate::domain::models_requests::fetch_answer_archive(url, &request)
            .await
            .map_err(|err| match err.error_type() {
                models::ModelErrorType::HttpRequest { status_code, .. }
                    if (400..500).contains(status_code) =>
                {
                    controller_err!(
                        BadRequest,
                        "The answer could not be repacked.".to_string(),
                        err
                    )
                }
                _ => err.into(),
            })?;
        return token.authorized_ok(
            HttpResponse::Ok()
                .content_type(format.mime())
                .append_header((
                    "content-disposition",
                    attachment_content_disposition(&format.rename(&file.name)),
                ))
                .append_header(("cache-control", "no-store"))
                .body(repacked),
        );
    }
    let path = Path::new(&file.path);
    let url = file_store
        .get_direct_attachment_download_url(path, &download_file_name(None, Some(&file.name), path))
        .await
        .map_err(|err| controller_err!(NotFound, "File not found".to_string(), err))?;
    token.authorized_ok(
        HttpResponse::Found()
            .append_header(("location", url))
            .append_header(("cache-control", "no-store"))
            .finish(),
    )
}

/// The repacking service's URL and the request asking it to repack `file`. 404s when the
/// answer's service offers no repacking.
async fn answer_archive_request(
    conn: &mut PgConnection,
    file: &models::file_uploads::FileUploadRef,
    exercise_task_id: Uuid,
    format: AnswerArchiveFormat,
    include_template: bool,
    base_url: &str,
    jwt_key: &JwtKey,
) -> Result<(Url, AnswerArchiveRequest), ControllerError> {
    let task = models::exercise_tasks::get_exercise_task_by_id(conn, exercise_task_id).await?;
    let service =
        models::exercise_services::get_exercise_service_by_exercise_type(conn, &task.exercise_type)
            .await?;
    let not_offered = || {
        controller_err!(
            NotFound,
            "This answer cannot be downloaded in that form.".to_string()
        )
    };
    let info = models::exercise_service_info::get_service_info_by_exercise_service(conn, &service)
        .await?
        .ok_or_else(not_offered)?;
    let url = models::exercise_services::get_internal_answer_archive_url(&service, &info)?
        .ok_or_else(not_offered)?;
    let download_url = claimed_file_url(
        base_url,
        jwt_key,
        DownloadClaim::expiring_in_1_hour(file.id),
    )
    .map_err(|err| {
        controller_err!(
            InternalServerError,
            "Failed to sign the download claim".to_string(),
            err
        )
    })?;
    let mime = models::file_uploads::get_details_by_path(conn, &file.path)
        .await?
        .mime;
    let request = AnswerArchiveRequest {
        answer: AnswerArchiveFile {
            name: file.name.clone(),
            mime,
            download_url,
        },
        public_spec: task.public_spec,
        format,
        include_template,
    };
    Ok((url, request))
}

/// Lets the viewer download an answer file if they may see an answer it belongs to: as its
/// student, as staff of its exercise, or through `share`, by the share view's own rules. Returns
/// the answer that grants the access.
async fn authorize_answer_file_download(
    conn: &mut PgConnection,
    viewer: Option<Uuid>,
    file_upload_id: Uuid,
    share: Option<Uuid>,
) -> Result<
    (
        AuthorizationToken,
        models::exercise_task_submission_files::AnswerFileHolder,
    ),
    ControllerError,
> {
    let holders =
        models::exercise_task_submission_files::get_answer_file_holders(conn, file_upload_id)
            .await?;
    if holders.is_empty() {
        return Err(controller_err!(NotFound, "File not found".to_string()));
    }
    let Some(viewer) = viewer else {
        return Err(controller_err!(
            Unauthorized,
            "Log in to download the answer.".to_string()
        ));
    };
    if let Some(holder) = holders.iter().find(|holder| holder.user_id == viewer) {
        return Ok((skip_authorize(), holder.clone()));
    }
    for holder in &holders {
        if let Ok(token) = authorize(
            conn,
            Act::Teach,
            Some(viewer),
            Res::Exercise(holder.exercise_id),
        )
        .await
        {
            return Ok((token, holder.clone()));
        }
    }
    let Some(share) = share else {
        return Err(controller_err!(
            Forbidden,
            "Only the student who sent the answer and course staff can download it.".to_string()
        ));
    };
    let share = models::exercise_slide_submission_shares::get_by_id(conn, share).await?;
    let shared_holder = holders.into_iter().find(|holder| {
        (holder.exercise_slide_submission_id.is_some()
            && holder.exercise_slide_submission_id == share.exercise_slide_submission_id)
            || (holder.exercise_answer_snapshot_id.is_some()
                && holder.exercise_answer_snapshot_id == share.exercise_answer_snapshot_id)
    });
    let Some(holder) = shared_holder else {
        return Err(controller_err!(
            NotFound,
            "The share does not show this file".to_string()
        ));
    };
    let token = crate::controllers::main_frontend::shared_submissions::authorize_share_view(
        conn, viewer, &share,
    )
    .await?;
    Ok((token, holder))
}

/// Stores the multipart parts and binds them to the exercise and user, and to `proof` if any, so
/// that a failure to record the binding cannot leave uploads the reaper is unable to find.
///
/// The transaction opens only after the last byte has been streamed: the multipart body has no time
/// limit, so opening it first would pin a pool connection `idle in transaction` for the whole
/// upload.
async fn store_answer_uploads(
    conn: &mut PgConnection,
    destination: &file_uploading::AnswerUploadDestination,
    proof: Option<&UploadProof>,
    payload: Multipart,
    file_store: &dyn FileStore,
    uploaded_paths: &mut Vec<file_uploading::ExerciseServiceUploadCleanup>,
    app_conf: &ApplicationConfiguration,
) -> Result<Vec<file_uploading::ExerciseServiceUpload>, ControllerError> {
    let streamed = file_uploading::stream_exercise_service_upload(
        file_uploading::UploadPathScheme::Answer(destination),
        payload,
        file_store,
        uploaded_paths,
        app_conf,
    )
    .await?;

    let mut tx = conn.begin().await?;
    let uploads = file_uploading::record_exercise_service_upload(
        &mut tx,
        streamed,
        Some(destination.user_id),
    )
    .await?;
    let file_upload_ids: Vec<Uuid> = uploads.iter().map(|upload| upload.entry.id).collect();
    models::exercise_answer_uploads::insert_many(
        &mut tx,
        destination.exercise_id,
        destination.user_id,
        &file_upload_ids,
        models::exercise_answer_uploads::AnswerUploadOrigin::Iframe,
    )
    .await?;
    if let Some(proof) = proof {
        proof.bind(&mut tx, &file_upload_ids).await?;
    }
    tx.commit().await?;
    Ok(uploads)
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/uploads/{tail:.*}", web::get().to(serve_upload))
        .route(
            "/answer-uploads/{exercise_task_id}",
            web::post().to(upload_answer_files),
        )
        .route(
            "/claimed/{file_upload_id}",
            web::get().to(redirect_claimed_file),
        )
        .route(
            "/answers/{file_upload_id}",
            web::get().to(redirect_answer_file),
        )
        .route(
            "/{exercise_service_slug}",
            web::post().to(upload_from_exercise_service),
        )
        .route("{tail:.*}", web::get().to(redirect_to_storage_service));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exercise_upload_openapi_body_is_a_string_keyed_binary_map() {
        let document = serde_json::to_value(FilesApiDoc::openapi()).unwrap();
        let schema = document
            .pointer("/paths/~1{exercise_service_slug}/post/requestBody/content/multipart~1form-data/schema")
            .unwrap();

        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"]["type"], "string");
        assert_eq!(schema["additionalProperties"]["format"], "binary");
    }
}

#[cfg(test)]
mod answer_upload_tests {
    use super::*;
    use crate::domain::models_requests::JwtKey;
    use crate::test_helper::*;
    use actix_session::{SessionMiddleware, storage::CookieSessionStore};
    use actix_web::cookie::{Cookie, Key, SameSite};
    use actix_web::http::StatusCode;
    use actix_web::{App, test};
    use chrono::{Duration, Utc};
    use models::exercise_answer_uploads::AnswerUploadBinding;
    use models::exercise_answer_uploads::AnswerUploadOrigin;
    use std::sync::Arc;

    const BOUNDARY: &str = "answeruploadboundary";
    const SESSION_KEY_BYTES: &[u8] =
        b"answer-upload-tests-cookie-signing-key-that-is-long-enough-abcdef";

    /// Puts a user into the session without going through a login flow, so `AuthUser` resolves.
    async fn test_login(user_id: web::Path<Uuid>, session: actix_session::Session) -> HttpResponse {
        let now = Utc::now();
        crate::domain::authentication::remember(
            &session,
            models::users::User {
                id: *user_id,
                created_at: now,
                updated_at: now,
                deleted_at: None,
                upstream_id: None,
                email_domain: None,
            },
        )
        .expect("remember the user");
        HttpResponse::Ok().finish()
    }

    /// The routes under a real actix app, mounted where they are mounted in production so the path
    /// the tests send is the path a browser sends.
    macro_rules! files_app {
        () => {{
            let pool = PgPool::connect(&isolated_database_url().await)
                .await
                .expect("pool");
            let file_store: Arc<dyn FileStore> = Arc::new(temp_file_store());
            test::init_service(
                App::new()
                    .app_data(web::Data::new(pool))
                    .app_data(web::Data::from(file_store))
                    .app_data(web::Data::new(init_app_conf().expect("app conf")))
                    .app_data(web::Data::new(JwtKey::test_key()))
                    .app_data(web::Data::new(
                        crate::domain::answer_proof::test_support::proofs(true),
                    ))
                    .service(
                        web::resource("/test-login/{user_id}").route(web::post().to(test_login)),
                    )
                    .service(web::scope("/api/v0/files").configure(_add_routes))
                    .wrap(
                        SessionMiddleware::builder(
                            CookieSessionStore::default(),
                            Key::from(SESSION_KEY_BYTES),
                        )
                        .cookie_secure(false)
                        .cookie_same_site(SameSite::Lax)
                        .cookie_path("/".to_string())
                        .build(),
                    ),
            )
            .await
        }};
    }

    macro_rules! login {
        ($app:expr, $user:expr) => {{
            let request = test::TestRequest::post()
                .uri(&format!("/test-login/{}", $user))
                .to_request();
            let response = test::call_service(&$app, request).await;
            assert_eq!(response.status(), StatusCode::OK);
            response
                .response()
                .cookies()
                .next()
                .expect("session cookie")
                .into_owned()
        }};
    }

    fn multipart_body(parts: &[(Uuid, &str, &str)]) -> Vec<u8> {
        let mut body = String::new();
        for (field_name, file_name, contents) in parts {
            body.push_str(&format!("--{BOUNDARY}\r\n"));
            body.push_str(&format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{file_name}\"\r\n"
            ));
            body.push_str("Content-Type: application/octet-stream\r\n\r\n");
            body.push_str(contents);
            body.push_str("\r\n");
        }
        body.push_str(&format!("--{BOUNDARY}--\r\n"));
        body.into_bytes()
    }

    fn upload_request(
        uri: &str,
        session: Option<&Cookie<'static>>,
        parts: &[(Uuid, &str, &str)],
    ) -> test::TestRequest {
        let mut request = test::TestRequest::post()
            .uri(uri)
            .insert_header((
                "Content-Type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ))
            .set_payload(multipart_body(parts));
        if let Some(cookie) = session {
            request = request.cookie(cookie.clone());
        }
        request
    }

    fn answer_upload_uri(exercise_task_id: Uuid) -> String {
        format!("/api/v0/files/answer-uploads/{exercise_task_id}")
    }

    #[actix_web::test]
    async fn answer_uploads_reject_anonymous_callers() {
        let app = files_app!();
        let request = upload_request(
            &answer_upload_uri(Uuid::new_v4()),
            None,
            &[(Uuid::new_v4(), "a.txt", "first")],
        )
        .to_request();

        let response = test::call_service(&app, request).await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[actix_web::test]
    async fn answer_uploads_to_a_missing_exercise_task_are_not_found() {
        let app = files_app!();
        let cookie = login!(app, Uuid::new_v4());
        let request = upload_request(
            &answer_upload_uri(Uuid::new_v4()),
            Some(&cookie),
            &[(Uuid::new_v4(), "a.txt", "first")],
        )
        .to_request();

        let response = test::call_service(&app, request).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    /// A literal first segment must reach this handler rather than the slug route's wildcard, which
    /// would silently accept the upload without binding it to anyone.
    #[actix_web::test]
    async fn the_answer_upload_path_is_not_shadowed_by_the_slug_route() {
        let app = files_app!();
        let parts = [(Uuid::new_v4(), "a.txt", "first")];

        let bound = test::call_service(
            &app,
            upload_request(&answer_upload_uri(Uuid::new_v4()), None, &parts).to_request(),
        )
        .await;
        let by_slug = test::call_service(
            &app,
            upload_request("/api/v0/files/example-exercise", None, &parts).to_request(),
        )
        .await;

        // The slug route rejects an anonymous caller as unprocessable, this one as unauthorized.
        assert_eq!(bound.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(by_slug.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// The ids of a committed course fixture the answer-upload route can be pointed at.
    struct CourseTask {
        user: Uuid,
        exercise: Uuid,
        task: Uuid,
    }

    /// Builds a course with one exercise task, optionally enrolling the user on it.
    ///
    /// Committed because the handler runs on a pool connection of its own and cannot see fixtures
    /// left uncommitted.
    async fn course_task(enrolled: bool) -> CourseTask {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: user, :org, :course, instance: instance, :course_module, :chapter, :page, exercise: exercise, :slide, task: task);
        if enrolled {
            models::course_instance_enrollments::insert_enrollment_and_set_as_current(
                tx.as_mut(),
                models::course_instance_enrollments::NewCourseInstanceEnrollment {
                    course_id: course,
                    course_instance_id: instance.id,
                    user_id: user,
                },
            )
            .await
            .expect("the enrollment");
        }
        tx.commit().await;
        CourseTask {
            user,
            exercise,
            task,
        }
    }

    /// Commits a passed deadline onto the fixture's exercise, which is an exercise setting rather
    /// than user state and so has to be visible to the request's own connection.
    async fn expire_deadline(exercise: Uuid) {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        models::exercises::set_deadline(
            tx.as_mut(),
            exercise,
            Some(Utc::now() - Duration::days(1)),
        )
        .await
        .expect("the deadline update");
        tx.commit().await;
    }

    /// Commits a try limit of zero, so every slide of the fixture's exercise is already exhausted.
    async fn exhaust_tries(exercise: Uuid) {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        models::exercises::set_try_limit(tx.as_mut(), exercise, true, Some(0))
            .await
            .expect("the try limit update");
        tx.commit().await;
    }

    async fn upload_status(fixture: &CourseTask) -> StatusCode {
        upload_status_at(fixture, &answer_upload_uri(fixture.task)).await
    }

    async fn upload_status_at(fixture: &CourseTask, uri: &str) -> StatusCode {
        let app = files_app!();
        let cookie = login!(app, fixture.user);
        let request =
            upload_request(uri, Some(&cookie), &[(Uuid::new_v4(), "a.txt", "first")]).to_request();

        test::call_service(&app, request).await.status()
    }

    fn snapshot_upload_uri(exercise_task_id: Uuid) -> String {
        format!("{}?for=snapshot", answer_upload_uri(exercise_task_id))
    }

    /// A paste uses no try, so its files are taken when a submission's would not be.
    #[actix_web::test]
    async fn snapshot_uploads_are_taken_past_the_deadline_and_out_of_tries() {
        let fixture = course_task(true).await;
        expire_deadline(fixture.exercise).await;
        exhaust_tries(fixture.exercise).await;

        assert_eq!(
            upload_status_at(&fixture, &snapshot_upload_uri(fixture.task)).await,
            StatusCode::OK
        );
    }

    #[actix_web::test]
    async fn snapshot_uploads_from_a_user_who_never_enrolled_are_rejected() {
        let fixture = course_task(false).await;

        assert_eq!(
            upload_status_at(&fixture, &snapshot_upload_uri(fixture.task)).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[actix_web::test]
    async fn answer_uploads_from_a_user_who_is_not_enrolled_are_rejected() {
        let fixture = course_task(false).await;

        assert_eq!(upload_status(&fixture).await, StatusCode::UNAUTHORIZED);
    }

    #[actix_web::test]
    async fn answer_uploads_past_the_exercise_deadline_are_rejected() {
        let fixture = course_task(true).await;
        expire_deadline(fixture.exercise).await;

        assert_eq!(
            upload_status(&fixture).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[actix_web::test]
    async fn answer_uploads_from_a_user_out_of_tries_are_rejected() {
        let fixture = course_task(true).await;
        exhaust_tries(fixture.exercise).await;

        assert_eq!(
            upload_status(&fixture).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[actix_web::test]
    async fn answer_uploads_return_bound_database_ids_in_request_order() {
        let CourseTask {
            user,
            exercise,
            task,
        } = course_task(true).await;
        let app = files_app!();
        let cookie = login!(app, user);
        let first_field = Uuid::new_v4();
        let second_field = Uuid::new_v4();
        let request = upload_request(
            &answer_upload_uri(task),
            Some(&cookie),
            &[
                (first_field, "a.tar.zst", "first"),
                (second_field, "b.txt", "second"),
            ],
        )
        .to_request();

        let response = test::call_service(&app, request).await;
        assert_eq!(response.status(), StatusCode::OK);
        let entries: Vec<serde_json::Value> = test::read_body_json(response).await;

        let ids: Vec<Uuid> = entries
            .iter()
            .map(|entry| {
                Uuid::parse_str(entry["id"].as_str().expect("an id string")).expect("a uuid id")
            })
            .collect();
        assert_eq!(ids.len(), 2);
        assert!(!ids.contains(&first_field) && !ids.contains(&second_field));

        let mut conn = IsolatedConn::init().await;
        let mut check = conn.begin().await;
        let stored = models::file_uploads::get_many(check.as_mut(), &ids)
            .await
            .expect("file uploads");
        let names: Vec<&str> = ids
            .iter()
            .map(|id| {
                stored
                    .iter()
                    .find(|file| &file.id == id)
                    .map(|file| file.name.as_str())
                    .expect("a file upload row for every returned id")
            })
            .collect();
        assert_eq!(names, vec!["a.tar.zst", "b.txt"]);

        let bindings =
            models::exercise_answer_uploads::get_by_file_upload_ids(check.as_mut(), &ids)
                .await
                .expect("the bindings");
        assert_eq!(bindings.len(), 2);
        for AnswerUploadBinding {
            file_upload_id,
            exercise_id,
            user_id,
            origin,
        } in bindings
        {
            assert!(ids.contains(&file_upload_id));
            assert_eq!(exercise_id, exercise);
            assert_eq!(user_id, user);
            assert_eq!(origin, AnswerUploadOrigin::Iframe);
        }
        check.rollback().await;
    }
}

#[cfg(test)]
mod claimed_file_tests {
    use super::*;
    use crate::domain::models_requests::DOWNLOAD_CLAIM_PARAM;
    use crate::test_helper::*;
    use actix_web::http::StatusCode;
    use actix_web::{App, test};
    use std::sync::Arc;

    macro_rules! claimed_files_app {
        ($file_store:expr) => {{
            let pool = PgPool::connect(&isolated_database_url().await)
                .await
                .expect("pool");
            test::init_service(
                App::new()
                    .app_data(web::Data::new(pool))
                    .app_data(web::Data::from($file_store))
                    .app_data(web::Data::new(JwtKey::test_key()))
                    .service(web::scope("/api/v0/files").configure(_add_routes)),
            )
            .await
        }};
    }

    fn claimed_uri(file_upload_id: Uuid, claim: &str) -> String {
        format!("/api/v0/files/claimed/{file_upload_id}?{DOWNLOAD_CLAIM_PARAM}={claim}")
    }

    fn claim_for(file_upload_id: Uuid) -> String {
        DownloadClaim::expiring_in_1_day(file_upload_id)
            .sign(&JwtKey::test_key())
            .expect("signing should succeed")
    }

    /// A stored object with a `file_uploads` row pointing at it.
    async fn stored_file(store: &Arc<dyn FileStore>) -> (String, Uuid) {
        stored_file_at(
            store,
            &format!("claimed-file-tests/{}.txt", Uuid::new_v4()),
            "answer.txt",
        )
        .await
    }

    async fn stored_file_at(store: &Arc<dyn FileStore>, path: &str, name: &str) -> (String, Uuid) {
        store
            .upload(Path::new(path), b"contents".to_vec(), "text/plain")
            .await
            .expect("the stored object");
        let id = insert_file_upload(path, name).await;
        (path.to_string(), id)
    }

    /// Records a stored object, committing so the handler's own connection can see it.
    async fn insert_file_upload(path: &str, name: &str) -> Uuid {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let id = models::file_uploads::insert(tx.as_mut(), name, path, "text/plain", None, Some(8))
            .await
            .expect("the file upload row");
        tx.commit().await;
        id
    }

    async fn soft_delete_file_upload(id: Uuid) {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        models::file_uploads::delete_and_fetch_path(tx.as_mut(), id)
            .await
            .expect("the file upload row");
        tx.commit().await;
    }

    async fn claimed_redirect_location(store: &Arc<dyn FileStore>, id: Uuid) -> String {
        let app = claimed_files_app!(Arc::clone(store));
        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&claimed_uri(id, &claim_for(id)))
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FOUND);
        response
            .headers()
            .get("location")
            .expect("a location header")
            .to_str()
            .expect("an ascii location")
            .to_string()
    }

    #[actix_web::test]
    async fn a_claimed_file_redirects_without_its_stored_name() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let (path, id) = stored_file_at(
            &store,
            &format!("claimed-file-tests/{}.tar.zst", Uuid::new_v4()),
            "kaisa-virtanen.tar.zst",
        )
        .await;
        let expected_url = store
            .get_direct_download_url(Path::new(&path))
            .await
            .expect("the store url");

        let location = claimed_redirect_location(&store, id).await;
        assert_eq!(location, expected_url);
        assert!(!location.contains("kaisa-virtanen"));
    }

    /// Naming a single file is what keeps a service from reaching any other one, so a claim must
    /// not authorize the file the path names.
    #[actix_web::test]
    async fn a_claim_for_another_file_is_rejected() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let (_path, id) = stored_file(&store).await;
        let app = claimed_files_app!(Arc::clone(&store));

        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&claimed_uri(id, &claim_for(Uuid::new_v4())))
                .to_request(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[actix_web::test]
    async fn a_tampered_claim_is_rejected() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let app = claimed_files_app!(Arc::clone(&store));
        let id = Uuid::new_v4();
        let mut claim = claim_for(id);
        claim.pop();

        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&claimed_uri(id, &claim))
                .to_request(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[actix_web::test]
    async fn a_request_without_a_claim_is_rejected() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let app = claimed_files_app!(Arc::clone(&store));

        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&format!("/api/v0/files/claimed/{}", Uuid::new_v4()))
                .to_request(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[actix_web::test]
    async fn a_soft_deleted_file_is_not_found() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let (_path, id) = stored_file(&store).await;
        soft_delete_file_upload(id).await;
        let app = claimed_files_app!(Arc::clone(&store));

        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&claimed_uri(id, &claim_for(id)))
                .to_request(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    /// A literal first segment must reach this handler rather than the catch-all, which serves any
    /// path with no authorization at all.
    #[actix_web::test]
    async fn the_claimed_file_path_is_not_shadowed_by_the_catch_all() {
        let store: Arc<dyn FileStore> = Arc::new(temp_file_store());
        let path = format!("claimed/{}", Uuid::new_v4());
        store
            .upload(Path::new(&path), b"contents".to_vec(), "text/plain")
            .await
            .expect("the stored object");
        let app = claimed_files_app!(Arc::clone(&store));

        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(&format!("/api/v0/files/{path}"))
                .to_request(),
        )
        .await;

        // Reaching the catch-all would redirect to the object that is really there; this handler
        // instead refuses a request carrying no claim.
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
