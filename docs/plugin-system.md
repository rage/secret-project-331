# Plugin System Developer Documentation

This documentation provides guidance on adding new exercise types to this Learning Management System (host system) with plugins. Plugins are independent web applications that integrate with the host system by implementing specific user interfaces and REST APIs.

This repo has several examples of plugins.

- services/quizzes - Provides multiple-choice questions, essays, etc.
- services/example-exercise - An example plugin
- services/tmc - Provides programming exercises

External examples:

- https://github.com/rage/language-exercise-service
- https://github.com/rage/factor-analysis-exercise-service

## Creating a new exercise service

The fastest way to start a new plugin is the scaffolding CLI. Outside this repo, run:

```bash
pnpm create @moocfi/exercise-service
```

This generates a standalone TanStack Start (rsbuild bundler) service that depends on the published `@moocfi/exercise-*` packages from npm.

From a checkout of this repo, run the in-tree variant instead:

```bash
bin/create-exercise-service
```

Run inside the monorepo it vendors the shared exercise code into `src/shared-module/` (so you can scaffold against local, unpublished shared-module changes); run from the published package it wires the project to the `@moocfi/exercise-*` npm packages. See `shared-module/packages/create-exercise-service/README.md` for the prompts and what gets generated. The rest of this document explains the protocol the generated service implements.

### Shared packages on npm

The exercise-service helper packages are published to npm under the `@moocfi` scope, so a plugin developed outside this repo can depend on them directly instead of copying source:

- `@moocfi/exercise-protocol` - protocol types, guards, and constants (zero dependencies)
- `@moocfi/exercise-client` - framework-agnostic iframe runtime engines
- `@moocfi/exercise-react` - React hooks, contexts, components, and styles
- `@moocfi/exercise-iframe-host` - host-side `MessageChannelIFrame` (for embedders)
- `@moocfi/exercise-service-test-utils` - host emulator and Playwright helpers for tests

They ship ESM and expose the same deep import paths the in-repo code uses (for example `@moocfi/exercise-react/react/hooks/useFileUpload`). See `shared-module/Readme.md` for how these are built and released.

## Overview

Plugins add new exercise types to the system. Each plugin is an independent web application hosted on a separate server and must implement the following:

1. **Internal Data Types**: Defined by the plugin to represent exercise configurations, answers, and feedback.
2. **User Interfaces**: Accessed through IFrames and communicated with via the [Channel Messaging API](https://developer.mozilla.org/en-US/docs/Web/API/Channel_Messaging_API). These interfaces handle the unique parts of the exercise, while the host system provides common UI elements like exercise names, instructions, points information, and submission buttons.
3. **REST API Endpoints**: Consumed by the host system backend to perform operations like grading and generating exercise specifications.

## Implementation Summary

As a plugin developer, you need to implement:

### User Interfaces (Consumed through IFrames)

- **Exercise Editor View**: For teachers to create and configure exercises.
- **Answer Exercise View**: For students to attempt exercises.
- **View Submission View**: For displaying submitted answers and feedback.
- **Communication Protocol**: Using the Channel Messaging API to communicate between the IFrame and the parent host system page.

### REST API Endpoints (Consumed by the Backend)

- **Service Info Endpoint**: Provides metadata about the plugin and lists other endpoint paths.
- **User Interface IFrame Endpoint**: Serves the HTML content for the plugin's IFrames.
- **Public Spec Generator Endpoint**: Generates a public specification (`public_spec`) from a private specification (`private_spec`).
- **Model Solution Spec Generator Endpoint**: Generates a model solution specification (`model_solution_spec`) from a `private_spec`.
- **Grade Endpoint**: Grades a student's answer.

## User Interfaces (Consumed through IFrames)

### Overview

The plugin's user interfaces are embedded in the host system via IFrames. Communication between the host system and the plugin's IFrame is handled using the Channel Messaging API. The plugin's UI only needs to implement the unique parts of the exercise interface, while common UI elements (exercise name, points, instructions, etc.) are rendered by the host system.

### Establishing Communication Between Parent and IFrame

To facilitate communication between the host system and the plugin's IFrame, a `MessageChannel` is established. Here's how it works:

1. **IFrame Load Event**: The IFrame waits for its content to load completely.
2. **IFrame Readiness Message**: The IFrame sends a `postMessage` to the parent, indicating it is ready to receive the `MessagePort`.
3. **Parent Provides MessagePort**: The parent listens for the readiness message and responds by transferring one end of the `MessageChannel` (`MessagePort`) back to the IFrame.
4. **Communication Established**: Both the parent and IFrame attach event listeners to their respective `MessagePort` objects, enabling bidirectional communication.

### Messages in the Message Channel

Communication between the parent page and the IFrame is restricted to specific messages to ensure security and consistency.

#### Message Summary

| Message                        | From   | To     | Description                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------ | ------ | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `set-state`                    | Parent | IFrame | Sets the view and state of the IFrame. The IFrame discards its own state and switches to the specified view. After the parent reloads an `answer-exercise` IFrame, it may carry `answer_draft`, the last answer the IFrame reported, for restoring the form.                                                                                                                                                                    |
| `current-state`                | IFrame | Parent | Informs the parent that the IFrame's state has changed. Includes data, an optional `files` list of host file ids, and validity status. See below.                                                                                                                                                                                                                                                                               |
| `height-changed`               | IFrame | Parent | Notifies the parent that the content height has changed, allowing the parent to resize the IFrame.                                                                                                                                                                                                                                                                                                                              |
| `set-language`                 | Parent | IFrame | Informs the IFrame of the user's preferred language using IETF BCP 47 language tags.                                                                                                                                                                                                                                                                                                                                            |
| `open-link`                    | Iframe | Parent | The IFrame asks the parent to open a link in a new browser tab. The parent confirms with the user first. See below.                                                                                                                                                                                                                                                                                                             |
| `download-file`                | Iframe | Parent | The IFrame asks the parent to download a file for the user. Carries the `url` and an optional suggested `filename`. The parent confirms with the user first. See below.                                                                                                                                                                                                                                                         |
| `download-answer-file`         | Iframe | Parent | The IFrame asks the parent to download one of the answer's files. Carries the file's `fileId` and the choices to offer (`formats`, `canIncludeTemplate`). The parent asks how in its own dialog and downloads it. See below.                                                                                                                                                                                                    |
| `request-iframe-reload`        | Iframe | Parent | The IFrame encountered a serious client-side problem (for example, a failed chunk load) and asks the parent to reload it.                                                                                                                                                                                                                                                                                                       |
| `file-upload`                  | Iframe | Parent | The IFrame asks the parent to upload files on its behalf (plugins never store data themselves). Carries a `requestId` and an ordered `File[]`; it never sends file ids. See below.                                                                                                                                                                                                                                              |
| `upload-result`                | Parent | IFrame | The parent's reply to `file-upload`, echoing the `requestId`; on success carries ordered `{ id, url }[]` entries whose `id` is the host's own file id, on failure an error.                                                                                                                                                                                                                                                     |
| `open-dialog`                  | Iframe | Parent | The IFrame asks the parent to show a confirm/warning dialog and awaits the choice. Carries a `requestId` echoed back in `dialog-response`.                                                                                                                                                                                                                                                                                      |
| `dialog-response`              | Parent | IFrame | The parent's reply to `open-dialog` (whether the user confirmed), correlated by `requestId`.                                                                                                                                                                                                                                                                                                                                    |
| `create-paste`                 | Iframe | Parent | The IFrame asks for a link the student can share to get help. From `answer-exercise` the parent pastes the answers of every task on the slide, whatever their shape and validity: the last `current-state` of each, or the prepared answer of a task whose service declares `prepares_answers`. From `view-submission` it shares the submission shown. Only sent when the state said `can_create_paste`. Carries a `requestId`. |
| `paste-result`                 | Parent | IFrame | The parent's reply to `create-paste`, correlated by `requestId`: the link and a `pasteId`, or an already localized error, with `retryAfterSeconds` when waiting helps.                                                                                                                                                                                                                                                          |
| `remove-paste`                 | Iframe | Parent | The IFrame asks the parent to remove a link from `paste-result`, named by its `pasteId`, so it no longer opens. Carries a `requestId`.                                                                                                                                                                                                                                                                                          |
| `remove-paste-result`          | Parent | IFrame | The parent's reply to `remove-paste`, correlated by `requestId`: success, or an already localized error.                                                                                                                                                                                                                                                                                                                        |
| `focus-first-invalid`          | Parent | IFrame | Optional. Asks the IFrame to scroll to and focus its first unanswered required item, after the student tried to submit an invalid answer.                                                                                                                                                                                                                                                                                       |
| `prepare-answer`               | Parent | IFrame | Sent to an `answer-exercise` IFrame right before the parent submits or pastes its answer, only when service info declares `prepares_answers`, one at a time. The IFrame may make one `file-upload`, posts the prepared answer in `current-state` if it changed, and replies with `answer-prepared`. See below.                                                                                                                  |
| `answer-prepared`              | IFrame | Parent | The reply to `prepare-answer`, echoing its `requestId`: success, or an already localized error that the parent shows and that stops the submit or paste.                                                                                                                                                                                                                                                                        |
| `request-repository-exercises` | Iframe | Parent | Programming-exercise (TMC) extension: the IFrame requests the list of repository exercises.                                                                                                                                                                                                                                                                                                                                     |
| `repository-exercises`         | Parent | Iframe | Programming-exercise (TMC) extension: the parent's reply, carrying the list of repository exercises.                                                                                                                                                                                                                                                                                                                            |
| `test-results`                 | Parent | IFrame | Programming-exercise (TMC) extension: delivers test-run results to the IFrame.                                                                                                                                                                                                                                                                                                                                                  |

> **File uploads.** Plugins do not store files themselves, the host does. To store files, the
> IFrame sends a `file-upload` message and the parent replies with an `upload-result`
> carrying the host's own file ids and stored URLs in the same order as the requested files. An
> answer made of those files names their ids in `current-state`'s `files`, in the order they should
> be graded and displayed; the ids belong there rather than inside `answer`, which the host does not
> read. The host verifies that every named id was uploaded by this student for this exercise, and
> rejects a `files` list that is empty, repeats an id, or names anything else. The editor's
> `private_spec_files` is a separate list with its own rules — an empty list is meaningful there,
> order is not, and the host checks only that it has an upload for each id. Don't hand-roll this: use the
> `useFileUpload(port)` hook (`exercise-react`) or the `ParentUploadClient` engine
> (`exercise-client`), which mirror the `useParentDialog` / `ParentDialogClient` request/response
> helpers. Note this is unrelated to `SpecRequest.upload_url`, which is a server-side upload URL used
> by the spec-generator endpoints.

> **Preparing answers.** An `answer-exercise` IFrame may upload only while it prepares its answer:
> the parent accepts one `file-upload` per `prepare-answer` and refuses every other one, because each
> stored file costs storage and the student proof of work. A plugin whose answers are files therefore
> declares `prepares_answers` in service info and uploads when it receives `prepare-answer`, right
> before the parent submits or pastes, rather than while the student edits. Before replying with
> `answer-prepared`, it posts a `current-state` naming the uploads, unless its last one already
> does. The parent stores the last `current-state` it received before the reply, and submits it only
> if it is `valid`. It gives up after two minutes or when the IFrame reloads, and ignores a later
> reply. The parent never sends a second `prepare-answer` while one is unanswered.

> **Links and downloads.** An exercise iframe is sandboxed without `allow-popups`, so a
> `target="_blank"` link does nothing, a same-tab navigation would replace the exercise, and browsers
> ignore the `download` attribute for cross-origin responses. Anything that should leave the iframe
> therefore goes through the parent: send `open-link` to open a URL in a new tab, or `download-file`
> to save one. The parent accepts only absolute `http:`/`https:` URLs and asks the user to confirm —
> in its own wording, showing the URL — before acting, so a plugin cannot open or download anything
> behind the user's back. A suggested `filename` is a hint: the parent strips directory components,
> and the browser may name the file from the response instead. Both messages are fire-and-forget: the
> parent never reports back what the user chose, so a plugin must not put any UI into a pending state
> waiting for the outcome. Use `requestOpenLink` / `requestFileDownload` (`exercise-client`) or the
> `useParentLinks(port)` hook (`exercise-react`) rather than posting the messages by hand.
>
> To download one of the answer's own files, send `download-answer-file` with its `AnswerFileRef.id`
> instead. The parent ignores a file without a `download_url` in the state it sent, asks in its own
> dialog for the archive format (from `formats`) and whether to include the exercise template (when
> `canIncludeTemplate`), downloads the file from its lasting link and tells the user if that fails.
> With nothing to choose it downloads at once. Use `requestAnswerFileDownload` or
> `useParentLinks(port).downloadAnswerFile`.

### Views

Plugins must implement the following views, each serving a specific purpose. Remember, these views should only include the unique parts of the exercise interface. Common UI elements are handled by the host system.

#### 1. Exercise Editor View

- **Purpose**: Allows teachers to create and configure exercises.
- **Inputs**: `private_spec` (via `set-state` message).
- **Outputs**: `private_spec` (via `current-state` message), plus `private_spec_files` from a
  plugin whose service info declares `declares_spec_files`.

#### 2. Answer Exercise View

- **Purpose**: Allows students to attempt exercises.
- **Inputs**: `public_spec`, optional `answer` (via `set-state` message).
- **Outputs**: `answer` (via `current-state` message).
- **`can_create_paste`**: `true` when the parent answers `create-paste` and `remove-paste`. A plugin
  may then offer the student a link to their answer, for example to ask for help. Any exercise type
  can: the parent pastes what the plugin last reported in `current-state`, prepared first when it
  declares `prepares_answers`. A paste uses no try and is accepted after the deadline.

#### 3. View Submission View

- **Purpose**: Displays submitted answers along with feedback.
- **Inputs**: `public_spec`, `answer`, optional `grading_feedback`, optional `model_solution_spec` (via `set-state` message).
  `grading` may be `null`: the submission is not graded yet, or the parent does not show its
  grading, as in an exam whose results are not out.
- **Outputs**: None (read-only).
- **`can_create_paste`**: as in Answer Exercise, but `create-paste` shares the submission shown
  instead of copying it.

### Data Types for User Interfaces

Plugins must define the following data types for their internal operations:

1. **`private_spec`**: Full configuration for an exercise, including structure, grading, and model solution.
2. **`public_spec`**: Information needed to render the exercise for students without revealing the correct answers.
3. **`model_solution_spec`**: Information needed to display the model solution to students.
4. **`answer`**: Represents what a student has answered in an exercise. For an answer that consists
   of uploaded files, the files themselves are the answer and are named by id in `current-state`'s
   `files`; `answer` then carries only the plugin's own metadata about them, and may be omitted.
5. **`grading_feedback`**: Data used to display feedback about the graded answer. On the wire this is the `feedback_json` field of the Grade endpoint's `GradingResult` (see below), which the host passes back to the View Submission view.

## REST API Endpoints (Consumed by the Backend)

The backend communicates with the plugin via REST to grade answers and generate exercise specifications. Plugins must implement:

1. **Service Info Endpoint**: Provides metadata about the plugin.
2. **User Interface IFrame Endpoint**: Serves the HTML content for the plugin's IFrames.
3. **Public Spec Generator Endpoint**: Generates a `public_spec` from a `private_spec`.
4. **Model Solution Spec Generator Endpoint**: Generates a `model_solution_spec` from a `private_spec`.
5. **Grade Endpoint**: Grades a student's answer.

### Endpoint Details

#### 1. Service Info Endpoint

- **Method**: GET
- **Purpose**: Defines the plugin and lists paths to all other endpoints.
- **Outputs**: the plugin's name, the path to each of the endpoints below and to the IFrame, and
  optional flags declaring what the plugin does: `has_custom_view`, `supports_native_client`,
  `produces_file_answers`, `declares_spec_files`, `prepares_answers`. Every flag defaults to off,
  so a plugin that omits them all is a valid plugin. `submission_cost` says how expensive grading
  one submission is: 1 is typical, about 4 runs code in a container; absent means 1.

> **Declaring the files a spec references.** A plugin that stores files in a spec should declare
> them, because the host cannot read a spec: it stores all three as opaque blobs, so a file whose
> only reference lives inside one looks exactly like an upload somebody abandoned. Declare by
> setting `declares_spec_files` in service info, which commits the plugin to two things:
>
> - the exercise editor lists every file the private spec references in `current-state`'s
>   `private_spec_files`, on **every** `current-state` — an empty list releases them all, while
>   omitting the list leaves the previous declaration standing;
> - the public-spec and model-solution endpoints answer with `{ "spec": ..., "files": [...] }`
>   instead of the bare spec, listing the files _that_ spec references. Both keys are required, and
>   `spec` is `null` for a spec the plugin has none of. This is the only way the host can learn
>   about a file uploaded during a derivation through `SpecRequest.upload_url`, which no private
>   spec ever names.
>
> Declaring is opt-in and lossless to skip: without it the host keeps every file the plugin ever
> uploaded, forever. With it, a file no live spec and no page-history version references is deleted
> a week after it was uploaded. Because page history counts, what actually gets reclaimed is uploads
> that never reached a save — a file replaced before saving, or an editing session that was closed —
> not files dropped from a spec that was once saved.
>
> Set the flag from a plugin's first deployment if it will ever need it. The host reads service info
> from a cache it refreshes about once a minute, so for a short window after the flag changes — and
> for the length of a rolling deploy — the host and the plugin can disagree about which response
> shape the spec endpoints use. The host rejects a bare spec from a plugin it believes declares, so
> that direction fails the save loudly; the other direction stores the envelope as the spec.

#### 2. User Interface IFrame Endpoint

- **Purpose**: Serves the HTML content for the plugin's IFrames.

#### 3. Public Spec Generator Endpoint

- **Method**: POST
- **Purpose**: Generates a `public_spec` from a `private_spec`.

#### 4. Model Solution Spec Generator Endpoint

- **Method**: POST
- **Purpose**: Generates a `model_solution_spec` from a `private_spec`.

#### 5. Grade Endpoint

- **Method**: POST
- **Purpose**: Grades a student's answer.

> **Who submitted.** The grading request carries `pseudonymous_user_id`: the submitter's
> pseudonym for this service, equal to the id the iframe sees. It stays the submitter's when a
> teacher triggers a regrade.

> **Grading a file answer.** The grading request carries `submission_files` alongside
> `submission_data`: the answer's files in the order the plugin named them in `current-state`'s
> `files`, and an empty list for an answer that has none. Each entry has the host `id` the plugin
> saw at upload time, the `name` and `mime` the student's browser reported, `size_bytes` (`null`
> only for a file stored before the host recorded sizes, so an unknown size is distinguishable from
> an empty file), and a `download_url` the plugin fetches the contents from. The URL is minted per
> request and expires — fetch it while grading, never store it. `submission_data` still carries
> whatever metadata the plugin put in the answer, and may be absent when the files are the whole
> answer.

#### 6. Private Spec Schema Endpoint (optional)

- **Method**: GET
- **Purpose**: Serves the JSON Schema of the plugin's private spec, so AI agents can validate a
  private spec they write before staging it.
- **Declared by**: `private_spec_schema_endpoint_path` in service info.
- **Outputs**: `{ "schema": <JSON Schema>, "examples"?: [...], "notes"?: "..." }`. `examples` are
  valid private specs to imitate; `notes` holds constraints the schema cannot express.

A plugin that omits the path, or answers 404, simply has no schema: the host treats both as "no
schema" and the plugin is otherwise unaffected.

## Input and Output Types Summary

### Views

| View Type           | Inputs                                                                               | Outputs                                                                   |
| ------------------- | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------- |
| **Exercise Editor** | `private_spec`                                                                       | `private_spec`, and `private_spec_files` from a plugin that declares them |
| **Answer Exercise** | `public_spec`, optional `answer`                                                     | `answer`                                                                  |
| **View Submission** | `public_spec`, `answer`, optional `grading_feedback`, optional `model_solution_spec` | None                                                                      |

### REST API Endpoints

| Endpoint Name                     | Inputs                                       | Outputs                                                                              |
| --------------------------------- | -------------------------------------------- | ------------------------------------------------------------------------------------ |
| **Service Info**                  | None                                         | Metadata                                                                             |
| **Public Spec Generator**         | `private_spec`                               | `public_spec`, wrapped as `{ spec, files }` by a plugin that declares its spec files |
| **Model Solution Spec Generator** | `private_spec`                               | `model_solution_spec`, wrapped the same way                                          |
| **Grade Endpoint**                | `private_spec`, `answer`, the answer's files | `GradingResult`                                                                      |

The Grade endpoint returns a `GradingResult`: `grading_progress` (`FullyGraded` \| `Pending` \| `PendingManual` \| `Failed`), `score_given`/`score_maximum`, `feedback_text`, and `feedback_json` (the plugin-defined `grading_feedback`).

## Example Scenarios

### Scenario 1: Editing and Saving an Exercise

1. Teacher opens the CMS to edit a page containing an exercise.
2. CMS loads the plugin IFrame and establishes communication.
3. CMS sends `set-state` with the current `private_spec` to the IFrame.
4. Teacher edits the exercise. Plugin sends `current-state` with the updated `private_spec`.
5. On save, CMS sends the latest `private_spec` to the backend.
6. Backend calls the Public Spec Generator and Model Solution Spec Generator endpoints.
7. Backend stores `private_spec`, `public_spec`, and `model_solution_spec`.

### Scenario 2: Answering and Grading an Exercise

1. Student opens course material containing the exercise.
2. Course material loads the plugin IFrame and establishes communication.
3. Course material sends `set-state` with the `public_spec` to the IFrame.
4. Student interacts with the exercise. Plugin sends `current-state` with the updated `answer`.
5. Student submits. Course material sends the `answer` to the backend.
6. Backend retrieves `private_spec` and calls the Grade endpoint with `private_spec`, `answer`, and — for a file answer — a `submission_files` list of download URLs for the files the answer named.
7. Plugin returns a `GradingResult` (`grading_progress`, `score_given`/`score_maximum`, `feedback_text`, `feedback_json`). Backend stores this.
8. Course material sends `set-state` to switch the IFrame to the View Submission view with `public_spec`, `answer`, `grading_feedback`, and optionally `model_solution_spec`.

## Developer Tool: Playground

The [Playground](https://courses.mooc.fi/playground-tabs) simulates the host environment. Use it to preview your plugin's views, test the communication protocol, and inspect data types.
