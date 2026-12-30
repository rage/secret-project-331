/*
 * Generated type guards for "exercise-service-protocol-types.ts".
 * WARNING: Do not manually change this file.
 */
import type { MessageFromIframe, CurrentStateMessage, HeightChangedMessage, OpenLinkMessage, DownloadFileMessage, DownloadAnswerFileMessage, AnswerArchiveFormat, FileUploadMessage, FileUploadResultEntry, RequestRepositoryExercisesMessage, RequestIframeReloadMessage, OpenDialogMessage, CreatePasteMessage, RemovePasteMessage, AnswerPreparedMessage, MessageToIframe, SetLanguageMessage, SetStateMessage, UploadResultMessage, RepositoryExercisesMessage, TestResultsMessage, DialogResponseMessage, PasteResultMessage, RemovePasteResultMessage, FocusFirstInvalidMessage, PrepareAnswerMessage, UserInformation, UserVariablesMap, AnswerFileRef, AnswerExerciseIframeState, ViewSubmissionIframeState, ExerciseEditorIframeState, CustomViewIframeState, ExerciseIframeState, ExtendedIframeState, IframeViewType, NonGenericGradingRequest, NonGenericGradingResult } from "./exercise-service-protocol-types";

export function isMessageFromIframe(obj: unknown): obj is MessageFromIframe {
    const typedObj = obj as MessageFromIframe
    return (
        (isCurrentStateMessage(typedObj) as boolean ||
            isHeightChangedMessage(typedObj) as boolean ||
            isOpenLinkMessage(typedObj) as boolean ||
            isDownloadFileMessage(typedObj) as boolean ||
            isDownloadAnswerFileMessage(typedObj) as boolean ||
            isFileUploadMessage(typedObj) as boolean ||
            isRequestRepositoryExercisesMessage(typedObj) as boolean ||
            isRequestIframeReloadMessage(typedObj) as boolean ||
            isOpenDialogMessage(typedObj) as boolean ||
            isCreatePasteMessage(typedObj) as boolean ||
            isRemovePasteMessage(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "answer-prepared" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "answer-prepared" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string")
    )
}

export function isCurrentStateMessage(obj: unknown): obj is CurrentStateMessage {
    const typedObj = obj as CurrentStateMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "current-state" &&
        (typeof typedObj["files"] === "undefined" ||
            Array.isArray(typedObj["files"]) &&
            typedObj["files"].every((e: any) =>
                typeof e === "string"
            )) &&
        (typeof typedObj["private_spec_files"] === "undefined" ||
            Array.isArray(typedObj["private_spec_files"]) &&
            typedObj["private_spec_files"].every((e: any) =>
                typeof e === "string"
            )) &&
        (typeof typedObj["repository_exercise_id"] === "undefined" ||
            typedObj["repository_exercise_id"] === null ||
            typeof typedObj["repository_exercise_id"] === "string") &&
        typeof typedObj["valid"] === "boolean" &&
        (typeof typedObj["validityMessages"] === "undefined" ||
            Array.isArray(typedObj["validityMessages"]) &&
            typedObj["validityMessages"].every((e: any) =>
                typeof e === "string"
            )) &&
        (typeof typedObj["submittedElsewhere"] === "undefined" ||
            typedObj["submittedElsewhere"] === false ||
            typedObj["submittedElsewhere"] === true)
    )
}

export function isHeightChangedMessage(obj: unknown): obj is HeightChangedMessage {
    const typedObj = obj as HeightChangedMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "height-changed" &&
        typeof typedObj["data"] === "number"
    )
}

export function isOpenLinkMessage(obj: unknown): obj is OpenLinkMessage {
    const typedObj = obj as OpenLinkMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "open-link" &&
        typeof typedObj["data"] === "string"
    )
}

export function isDownloadFileMessage(obj: unknown): obj is DownloadFileMessage {
    const typedObj = obj as DownloadFileMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "download-file" &&
        typeof typedObj["url"] === "string" &&
        (typeof typedObj["filename"] === "undefined" ||
            typedObj["filename"] === null ||
            typeof typedObj["filename"] === "string")
    )
}

export function isDownloadAnswerFileMessage(obj: unknown): obj is DownloadAnswerFileMessage {
    const typedObj = obj as DownloadAnswerFileMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "download-answer-file" &&
        typeof typedObj["fileId"] === "string" &&
        (typeof typedObj["formats"] === "undefined" ||
            Array.isArray(typedObj["formats"]) &&
            typedObj["formats"].every((e: any) =>
                isAnswerArchiveFormat(e) as boolean
            )) &&
        (typeof typedObj["canIncludeTemplate"] === "undefined" ||
            typedObj["canIncludeTemplate"] === false ||
            typedObj["canIncludeTemplate"] === true)
    )
}

export function isAnswerArchiveFormat(obj: unknown): obj is AnswerArchiveFormat {
    const typedObj = obj as AnswerArchiveFormat
    return (
        (typedObj === "tar.zst" ||
            typedObj === "zip")
    )
}

export function isFileUploadMessage(obj: unknown): obj is FileUploadMessage {
    const typedObj = obj as FileUploadMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "file-upload" &&
        typeof typedObj["requestId"] === "string" &&
        Array.isArray(typedObj["files"]) &&
        typedObj["files"].every((e: any) =>
            e instanceof File
        )
    )
}

export function isFileUploadResultEntry(obj: unknown): obj is FileUploadResultEntry {
    const typedObj = obj as FileUploadResultEntry
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typeof typedObj["id"] === "string" &&
        typeof typedObj["url"] === "string"
    )
}

export function isRequestRepositoryExercisesMessage(obj: unknown): obj is RequestRepositoryExercisesMessage {
    const typedObj = obj as RequestRepositoryExercisesMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "request-repository-exercises"
    )
}

export function isRequestIframeReloadMessage(obj: unknown): obj is RequestIframeReloadMessage {
    const typedObj = obj as RequestIframeReloadMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "request-iframe-reload"
    )
}

export function isOpenDialogMessage(obj: unknown): obj is OpenDialogMessage {
    const typedObj = obj as OpenDialogMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "open-dialog" &&
        typeof typedObj["requestId"] === "string" &&
        (typedObj["dialogType"] === "confirm" ||
            typedObj["dialogType"] === "warning") &&
        typeof typedObj["title"] === "string" &&
        Array.isArray(typedObj["body"]) &&
        typedObj["body"].every((e: any) =>
            typeof e === "string"
        ) &&
        (typeof typedObj["confirmButtonLabel"] === "undefined" ||
            typedObj["confirmButtonLabel"] === null ||
            typeof typedObj["confirmButtonLabel"] === "string") &&
        (typeof typedObj["cancelButtonLabel"] === "undefined" ||
            typedObj["cancelButtonLabel"] === null ||
            typeof typedObj["cancelButtonLabel"] === "string")
    )
}

export function isCreatePasteMessage(obj: unknown): obj is CreatePasteMessage {
    const typedObj = obj as CreatePasteMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "create-paste" &&
        typeof typedObj["requestId"] === "string"
    )
}

export function isRemovePasteMessage(obj: unknown): obj is RemovePasteMessage {
    const typedObj = obj as RemovePasteMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "remove-paste" &&
        typeof typedObj["requestId"] === "string" &&
        typeof typedObj["pasteId"] === "string"
    )
}

export function isAnswerPreparedMessage(obj: unknown): obj is AnswerPreparedMessage {
    const typedObj = obj as AnswerPreparedMessage
    return (
        ((typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
            typedObj["message"] === "answer-prepared" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "answer-prepared" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string")
    )
}

export function isMessageToIframe(obj: unknown): obj is MessageToIframe {
    const typedObj = obj as MessageToIframe
    return (
        (isSetLanguageMessage(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isAnswerExerciseIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isViewSubmissionIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isExerciseEditorIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isCustomViewIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "upload-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true &&
            Array.isArray(typedObj["files"]) &&
            typedObj["files"].every((e: any) =>
                isFileUploadResultEntry(e) as boolean
            ) ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "upload-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string" ||
            isRepositoryExercisesMessage(typedObj) as boolean ||
            isTestResultsMessage(typedObj) as boolean ||
            isDialogResponseMessage(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true &&
            typeof typedObj["url"] === "string" &&
            typeof typedObj["pasteId"] === "string" ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string" &&
            (typeof typedObj["retryAfterSeconds"] === "undefined" ||
                typeof typedObj["retryAfterSeconds"] === "number") ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "remove-paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "remove-paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string" ||
            isFocusFirstInvalidMessage(typedObj) as boolean ||
            isPrepareAnswerMessage(typedObj) as boolean)
    )
}

export function isSetLanguageMessage(obj: unknown): obj is SetLanguageMessage {
    const typedObj = obj as SetLanguageMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "set-language" &&
        typeof typedObj["data"] === "string"
    )
}

export function isSetStateMessage(obj: unknown): obj is SetStateMessage {
    const typedObj = obj as SetStateMessage
    return (
        ((typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isAnswerExerciseIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isViewSubmissionIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isExerciseEditorIframeState(typedObj) as boolean ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "set-state" &&
            isCustomViewIframeState(typedObj) as boolean)
    )
}

export function isUploadResultMessage(obj: unknown): obj is UploadResultMessage {
    const typedObj = obj as UploadResultMessage
    return (
        ((typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
            typedObj["message"] === "upload-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true &&
            Array.isArray(typedObj["files"]) &&
            typedObj["files"].every((e: any) =>
                isFileUploadResultEntry(e) as boolean
            ) ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "upload-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string")
    )
}

export function isRepositoryExercisesMessage(obj: unknown): obj is RepositoryExercisesMessage {
    const typedObj = obj as RepositoryExercisesMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "repository-exercises" &&
        Array.isArray(typedObj["repository_exercises"]) &&
        typedObj["repository_exercises"].every((e: any) =>
            (e !== null &&
                typeof e === "object" ||
                typeof e === "function") &&
            typeof e["id"] === "string" &&
            typeof e["repository_id"] === "string" &&
            typeof e["part"] === "string" &&
            typeof e["name"] === "string" &&
            typeof e["repository_url"] === "string" &&
            Array.isArray(e["checksum"]) &&
            e["checksum"].every((e: any) =>
                typeof e === "number"
            ) &&
            typeof e["download_url"] === "string"
        )
    )
}

export function isTestResultsMessage(obj: unknown): obj is TestResultsMessage {
    const typedObj = obj as TestResultsMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "test-results"
    )
}

export function isDialogResponseMessage(obj: unknown): obj is DialogResponseMessage {
    const typedObj = obj as DialogResponseMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "dialog-response" &&
        typeof typedObj["requestId"] === "string" &&
        typeof typedObj["confirmed"] === "boolean"
    )
}

export function isPasteResultMessage(obj: unknown): obj is PasteResultMessage {
    const typedObj = obj as PasteResultMessage
    return (
        ((typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
            typedObj["message"] === "paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true &&
            typeof typedObj["url"] === "string" &&
            typeof typedObj["pasteId"] === "string" ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string" &&
            (typeof typedObj["retryAfterSeconds"] === "undefined" ||
                typeof typedObj["retryAfterSeconds"] === "number"))
    )
}

export function isRemovePasteResultMessage(obj: unknown): obj is RemovePasteResultMessage {
    const typedObj = obj as RemovePasteResultMessage
    return (
        ((typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
            typedObj["message"] === "remove-paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === true ||
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["message"] === "remove-paste-result" &&
            typeof typedObj["requestId"] === "string" &&
            (typedObj !== null &&
                typeof typedObj === "object" ||
                typeof typedObj === "function") &&
            typedObj["success"] === false &&
            typeof typedObj["error"] === "string")
    )
}

export function isFocusFirstInvalidMessage(obj: unknown): obj is FocusFirstInvalidMessage {
    const typedObj = obj as FocusFirstInvalidMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "focus-first-invalid"
    )
}

export function isPrepareAnswerMessage(obj: unknown): obj is PrepareAnswerMessage {
    const typedObj = obj as PrepareAnswerMessage
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["message"] === "prepare-answer" &&
        typeof typedObj["requestId"] === "string"
    )
}

export function isUserInformation(obj: unknown): obj is UserInformation {
    const typedObj = obj as UserInformation
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typeof typedObj["pseudonymous_id"] === "string" &&
        typeof typedObj["signed_in"] === "boolean"
    )
}

export function isUserVariablesMap(obj: unknown): obj is UserVariablesMap {
    const typedObj = obj as UserVariablesMap
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        Object.entries<any>(typedObj)
            .every(([key, _value]) => (typeof key === "string"))
    )
}

export function isAnswerFileRef(obj: unknown): obj is AnswerFileRef {
    const typedObj = obj as AnswerFileRef
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typeof typedObj["id"] === "string" &&
        typeof typedObj["url"] === "string" &&
        (typeof typedObj["download_url"] === "undefined" ||
            typeof typedObj["download_url"] === "string") &&
        typeof typedObj["name"] === "string" &&
        typeof typedObj["mime"] === "string" &&
        (typeof typedObj["size_bytes"] === "undefined" ||
            typeof typedObj["size_bytes"] === "number")
    )
}

export function isAnswerExerciseIframeState(obj: unknown): obj is AnswerExerciseIframeState {
    const typedObj = obj as AnswerExerciseIframeState
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["view_type"] === "answer-exercise" &&
        typeof typedObj["exercise_task_id"] === "string" &&
        isUserInformation(typedObj["user_information"]) as boolean &&
        (typeof typedObj["can_create_paste"] === "undefined" ||
            typedObj["can_create_paste"] === false ||
            typedObj["can_create_paste"] === true) &&
        (typeof typedObj["user_variables"] === "undefined" ||
            typedObj["user_variables"] === null ||
            isUserVariablesMap(typedObj["user_variables"]) as boolean) &&
        (typedObj["data"] !== null &&
            typeof typedObj["data"] === "object" ||
            typeof typedObj["data"] === "function") &&
        (typeof typedObj["data"]["previous_submission_files"] === "undefined" ||
            Array.isArray(typedObj["data"]["previous_submission_files"]) &&
            typedObj["data"]["previous_submission_files"].every((e: any) =>
                isAnswerFileRef(e) as boolean
            ))
    )
}

export function isViewSubmissionIframeState(obj: unknown): obj is ViewSubmissionIframeState {
    const typedObj = obj as ViewSubmissionIframeState
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["view_type"] === "view-submission" &&
        typeof typedObj["exercise_task_id"] === "string" &&
        isUserInformation(typedObj["user_information"]) as boolean &&
        (typeof typedObj["can_create_paste"] === "undefined" ||
            typedObj["can_create_paste"] === false ||
            typedObj["can_create_paste"] === true) &&
        (typeof typedObj["user_variables"] === "undefined" ||
            typedObj["user_variables"] === null ||
            isUserVariablesMap(typedObj["user_variables"]) as boolean) &&
        (typedObj["data"] !== null &&
            typeof typedObj["data"] === "object" ||
            typeof typedObj["data"] === "function") &&
        (typedObj["data"]["grading"] === null ||
            (typedObj["data"]["grading"] !== null &&
                typeof typedObj["data"]["grading"] === "object" ||
                typeof typedObj["data"]["grading"] === "function") &&
            (typedObj["data"]["grading"]["grading_progress"] === "Pending" ||
                typedObj["data"]["grading"]["grading_progress"] === "Failed" ||
                typedObj["data"]["grading"]["grading_progress"] === "FullyGraded" ||
                typedObj["data"]["grading"]["grading_progress"] === "PendingManual" ||
                typedObj["data"]["grading"]["grading_progress"] === "NotReady") &&
            typeof typedObj["data"]["grading"]["score_given"] === "number" &&
            typeof typedObj["data"]["grading"]["score_maximum"] === "number" &&
            (typedObj["data"]["grading"]["feedback_text"] === null ||
                typeof typedObj["data"]["grading"]["feedback_text"] === "string") &&
            (typeof typedObj["data"]["grading"]["set_user_variables"] === "undefined" ||
                (typedObj["data"]["grading"]["set_user_variables"] !== null &&
                    typeof typedObj["data"]["grading"]["set_user_variables"] === "object" ||
                    typeof typedObj["data"]["grading"]["set_user_variables"] === "function") &&
                Object.entries<any>(typedObj["data"]["grading"]["set_user_variables"])
                    .every(([key, _value]) => (typeof key === "string")))) &&
        (typeof typedObj["data"]["user_answer_files"] === "undefined" ||
            Array.isArray(typedObj["data"]["user_answer_files"]) &&
            typedObj["data"]["user_answer_files"].every((e: any) =>
                isAnswerFileRef(e) as boolean
            ))
    )
}

export function isExerciseEditorIframeState(obj: unknown): obj is ExerciseEditorIframeState {
    const typedObj = obj as ExerciseEditorIframeState
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["view_type"] === "exercise-editor" &&
        typeof typedObj["exercise_task_id"] === "string" &&
        isUserInformation(typedObj["user_information"]) as boolean &&
        (typeof typedObj["repository_exercises"] === "undefined" ||
            Array.isArray(typedObj["repository_exercises"]) &&
            typedObj["repository_exercises"].every((e: any) =>
                (e !== null &&
                    typeof e === "object" ||
                    typeof e === "function") &&
                typeof e["id"] === "string" &&
                typeof e["repository_id"] === "string" &&
                typeof e["part"] === "string" &&
                typeof e["name"] === "string" &&
                typeof e["repository_url"] === "string" &&
                Array.isArray(e["checksum"]) &&
                e["checksum"].every((e: any) =>
                    typeof e === "number"
                ) &&
                typeof e["download_url"] === "string"
            )) &&
        (typedObj["data"] !== null &&
            typeof typedObj["data"] === "object" ||
            typeof typedObj["data"] === "function")
    )
}

export function isCustomViewIframeState(obj: unknown): obj is CustomViewIframeState {
    const typedObj = obj as CustomViewIframeState
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typedObj["view_type"] === "custom-view" &&
        (typedObj["user_information"] !== null &&
            typeof typedObj["user_information"] === "object" ||
            typeof typedObj["user_information"] === "function") &&
        typeof typedObj["user_information"]["user_id"] === "string" &&
        (typedObj["user_information"]["first_name"] === null ||
            typeof typedObj["user_information"]["first_name"] === "string") &&
        (typedObj["user_information"]["last_name"] === null ||
            typeof typedObj["user_information"]["last_name"] === "string") &&
        (typeof typedObj["user_variables"] === "undefined" ||
            typedObj["user_variables"] === null ||
            isUserVariablesMap(typedObj["user_variables"]) as boolean) &&
        typeof typedObj["course_name"] === "string" &&
        (typedObj["module_completion_date"] === null ||
            typeof typedObj["module_completion_date"] === "string") &&
        (typedObj["data"] !== null &&
            typeof typedObj["data"] === "object" ||
            typeof typedObj["data"] === "function") &&
        Array.isArray(typedObj["data"]["submissions_by_exercise"]) &&
        typedObj["data"]["submissions_by_exercise"].every((e: any) =>
            (e !== null &&
                typeof e === "object" ||
                typeof e === "function") &&
            typeof e["exercise_id"] === "string" &&
            typeof e["exercise_name"] === "string" &&
            Array.isArray(e["exercise_tasks"]) &&
            e["exercise_tasks"].every((e: any) =>
                (e !== null &&
                    typeof e === "object" ||
                    typeof e === "function") &&
                typeof e["task_id"] === "string"
            )
        )
    )
}

export function isExerciseIframeState(obj: unknown): obj is ExerciseIframeState {
    const typedObj = obj as ExerciseIframeState
    return (
        (isAnswerExerciseIframeState(typedObj) as boolean ||
            isViewSubmissionIframeState(typedObj) as boolean ||
            isExerciseEditorIframeState(typedObj) as boolean)
    )
}

export function isExtendedIframeState(obj: unknown): obj is ExtendedIframeState {
    const typedObj = obj as ExtendedIframeState
    return (
        (isAnswerExerciseIframeState(typedObj) as boolean ||
            isViewSubmissionIframeState(typedObj) as boolean ||
            isExerciseEditorIframeState(typedObj) as boolean ||
            isCustomViewIframeState(typedObj) as boolean)
    )
}

export function isIframeViewType(obj: unknown): obj is IframeViewType {
    const typedObj = obj as IframeViewType
    return (
        (typedObj === "answer-exercise" ||
            typedObj === "view-submission" ||
            typedObj === "exercise-editor")
    )
}

export function isNonGenericGradingRequest(obj: unknown): obj is NonGenericGradingRequest {
    const typedObj = obj as NonGenericGradingRequest
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        typeof typedObj["grading_update_url"] === "string" &&
        (typeof typedObj["repository_exercise"] === "undefined" ||
            (typedObj["repository_exercise"] !== null &&
                typeof typedObj["repository_exercise"] === "object" ||
                typeof typedObj["repository_exercise"] === "function") &&
            typeof typedObj["repository_exercise"]["id"] === "string" &&
            typeof typedObj["repository_exercise"]["repository_id"] === "string" &&
            typeof typedObj["repository_exercise"]["part"] === "string" &&
            typeof typedObj["repository_exercise"]["name"] === "string" &&
            typeof typedObj["repository_exercise"]["repository_url"] === "string" &&
            Array.isArray(typedObj["repository_exercise"]["checksum"]) &&
            typedObj["repository_exercise"]["checksum"].every((e: any) =>
                typeof e === "number"
            ) &&
            typeof typedObj["repository_exercise"]["download_url"] === "string") &&
        Array.isArray(typedObj["submission_files"]) &&
        typedObj["submission_files"].every((e: any) =>
            (e !== null &&
                typeof e === "object" ||
                typeof e === "function") &&
            typeof e["id"] === "string" &&
            typeof e["name"] === "string" &&
            typeof e["mime"] === "string" &&
            (e["size_bytes"] === null ||
                typeof e["size_bytes"] === "number") &&
            typeof e["download_url"] === "string"
        ) &&
        (typeof typedObj["pseudonymous_user_id"] === "undefined" ||
            typedObj["pseudonymous_user_id"] === null ||
            typeof typedObj["pseudonymous_user_id"] === "string")
    )
}

export function isNonGenericGradingResult(obj: unknown): obj is NonGenericGradingResult {
    const typedObj = obj as NonGenericGradingResult
    return (
        (typedObj !== null &&
            typeof typedObj === "object" ||
            typeof typedObj === "function") &&
        (typedObj["grading_progress"] === "Pending" ||
            typedObj["grading_progress"] === "Failed" ||
            typedObj["grading_progress"] === "FullyGraded" ||
            typedObj["grading_progress"] === "PendingManual") &&
        typeof typedObj["score_given"] === "number" &&
        typeof typedObj["score_maximum"] === "number" &&
        (typedObj["feedback_text"] === null ||
            typeof typedObj["feedback_text"] === "string") &&
        (typeof typedObj["set_user_variables"] === "undefined" ||
            (typedObj["set_user_variables"] !== null &&
                typeof typedObj["set_user_variables"] === "object" ||
                typeof typedObj["set_user_variables"] === "function") &&
            Object.entries<any>(typedObj["set_user_variables"])
                .every(([key, _value]) => (typeof key === "string")))
    )
}
