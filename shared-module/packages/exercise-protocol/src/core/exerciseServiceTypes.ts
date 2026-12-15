export interface SpecRequest {
  request_id: string
  private_spec: unknown | null
  upload_url: string | null
  /**
   * The current version of the repository exercise the task uses, absent for a task that uses
   * none. Supersedes any copy the private spec embeds.
   */
  repository_exercise?: RepositoryExercise
}

export interface ExerciseServiceInfoApi {
  service_name: string
  user_interface_iframe_path: string
  grade_endpoint_path: string
  public_spec_endpoint_path: string
  model_solution_spec_endpoint_path: string
  has_custom_view?: boolean
  csv_export_definitions_endpoint_path?: string
  csv_export_answers_endpoint_path?: string
  /**
   * Whether this service can be answered from a native (non-browser) client. Declaring it is what
   * makes the service visible to the exercise-services client API, so a service that omits it is
   * never offered to such a client.
   */
  supports_native_client?: boolean
  /**
   * Whether this service's answers consist of uploaded files rather than JSON. Not the
   * native-client flag: it says nothing about which clients can answer the exercise, only what an
   * answer to it is made of. Gates teacher-facing tooling that only makes sense for file answers,
   * such as the answer-file archive download.
   */
  produces_file_answers?: boolean
  /**
   * Whether this service declares which stored files its specs reference. Declaring means two
   * things: the exercise editor lists the private spec's files in `current-state`'s
   * `private_spec_files`, and the public-spec and model-solution endpoints answer with
   * `{ spec, files }` instead of the bare spec.
   *
   * Declaring is what lets the host reclaim files this service uploaded and no longer uses — it
   * cannot read a spec, so without declarations it has no evidence any file is unused and keeps
   * every one forever. Opt-in for that reason: a service that omits this loses nothing.
   */
  declares_spec_files?: boolean
  /**
   * Where the host sends a cloned exercise repository to find its exercises
   * (`PrepareRepositoryRequest` → `PreparedRepository`). Exercise repositories need exactly one
   * service to declare it.
   */
  repository_preparation_endpoint_path?: string
  /**
   * Where AI agents fetch the JSON Schema of this service's private spec with GET
   * (`PrivateSpecSchemaResponse`), to validate a spec before staging it. Optional: the host treats
   * a missing path or a 404 as "no schema".
   */
  private_spec_schema_endpoint_path?: string
  /**
   * Where the host POSTs an `AnswerArchiveRequest` to get one answer file repacked: in another
   * archive format, or merged with the exercise template. The service answers with the archive as
   * the body. Optional: without it, answers download only as stored.
   */
  answer_archive_endpoint_path?: string
  /**
   * Roughly how expensive grading one submission is for the platform. 1 is typical; well below 1
   * (0.25) is trivially cheap, like a quiz answer checked in-process; about 4 runs code or tests in
   * a container, like tmc; up to 16 is very heavy. Absent means 1; the host clamps values to
   * 0.1–16.
   */
  submission_cost?: number
  /**
   * Whether the course material must send the iframe `PrepareAnswerMessage` right before
   * submitting or pasting. An `answer-exercise` iframe may upload files only while preparing, so a
   * service that uploads from the browser must declare this, or every upload is refused.
   */
  prepares_answers?: boolean
}

/** Request of `answer_archive_endpoint_path`. */
export interface AnswerArchiveRequest {
  /** The answer file; `download_url` carries a claim that expires within the hour. */
  answer: { name: string; mime: string; download_url: string }
  /** The answered task's public spec, which names the template the service may merge in. */
  public_spec: unknown
  format: "zip" | "tar.zst"
  include_template: boolean
}

/** Response of `private_spec_schema_endpoint_path`. */
export interface PrivateSpecSchemaResponse {
  /** JSON Schema of the private spec. */
  schema: Record<string, unknown>
  /** Valid private specs, for agents to imitate. */
  examples?: unknown[]
  /** Constraints the schema cannot express. */
  notes?: string
}

/** Sent to `repository_preparation_endpoint_path`. */
export interface PrepareRepositoryRequest {
  /** A `.tar.zst` of the repository checkout, without its `.git` directory. */
  checkout_download_url: string
}

export interface PreparedRepository {
  exercises: PreparedRepositoryExercise[]
}

/** One exercise of a prepared repository, which the host archives from the checkout. */
export interface PreparedRepositoryExercise {
  part: string
  name: string
  /** The exercise directory, relative to the checkout root, `/`-separated. */
  path: string
  /** Files the host writes into the exercise directory before archiving it, relative to it. */
  files: { path: string; contents: string }[]
  /** Kept with the exercise and handed back as `RepositoryExercise.details`. */
  details: unknown
}

/**
 * What the public-spec and model-solution endpoints of a service that declares its spec files
 * return, in place of the bare spec.
 */
export interface DerivedSpecResponse<S = unknown> {
  spec: S | null
  /** Host file ids the derived spec references. Files uploaded via `SpecRequest.upload_url` count. */
  files: string[]
}

export type GradingProgress = "Pending" | "Failed" | "FullyGraded" | "PendingManual" | "NotReady"

export interface ExerciseTaskGradingResult {
  grading_progress: GradingProgress
  score_given: number
  score_maximum: number
  feedback_text: string | null
  feedback_json: unknown | null
  set_user_variables?: Record<string, unknown>
}

/** One host-stored file that an answer consists of, as the host's own API returns it. */
export interface AnswerFile {
  id: string
  name: string
  mime: string
  /** Absent for a file stored before sizes were recorded; the host cannot back-fill it. */
  size_bytes?: number
  /** The file's position in the answer. The order is part of the answer. */
  order_number: number
  /** Host download URL. Needs no authentication; do not persist it. */
  url: string
}

export interface ExerciseTaskSubmission {
  id: string
  created_at: string
  updated_at: string
  deleted_at: string | null
  exercise_slide_submission_id: string
  exercise_task_id: string
  exercise_slide_id: string
  answer_kind: "json" | "file"
  /**
   * The exercise service's own JSON: the whole answer for a `json` answer, the service's metadata
   * about the files for a `file` one.
   */
  data_json: unknown | null
  /** The files the answer consists of. Absent when it has none. */
  data_files?: AnswerFile[]
  exercise_task_grading_id: string | null
  metadata: unknown | null
}

export interface StudentExerciseTaskSubmissionResult {
  submission: ExerciseTaskSubmission
  grading: ExerciseTaskGrading | null
  model_solution_spec: unknown | null
  exercise_task_exercise_service_slug: string
}

export interface ExerciseTaskGrading {
  id: string
  created_at: string
  updated_at: string
  exercise_slide_submission_id: string
  exercise_task_submission_id: string
  score_given: number
  score_maximum: number
  manually_reviewed: boolean
  grading_progress: GradingProgress
  activity_progress: string
  reviewing_stage: string
  selected_exercise_slide_id: string | null
  feedback_json: unknown | null
  feedback_text: string | null
  deleted_at: string | null
}

export interface RepositoryExercise {
  id: string
  repository_id: string
  part: string
  name: string
  repository_url: string
  checksum: number[]
  download_url: string
  /**
   * What the service reported about the exercise when it prepared the repository. Null before the
   * repository's first sync since the host started keeping it; absent from copies embedded before.
   */
  details?: unknown
}

export interface UserInfo {
  user_id: string
  first_name: string | null
  last_name: string | null
}
