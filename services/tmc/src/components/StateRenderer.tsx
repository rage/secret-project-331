import React from "react"
import { useTranslation } from "react-i18next"

import type { AnswerArchiveError } from "@/hooks/useIframeProtocol"
import { EXERCISE_SERVICE_CONTENT_ID } from "@/shared-module/exercise-protocol/core/constants"
import type { UploadResultMessage } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import withErrorBoundary from "@/shared-module/exercise-react/react/components/withErrorBoundary"
import withNoSsr from "@/shared-module/exercise-react/react/components/withNoSsr"
import { type BrowserTestOutcome, sendGateStatus } from "@/util/sendGate"
import type { ExerciseFile, ExerciseIframeState } from "@/util/stateInterfaces"

import AnswerExercise from "./AnswerExercise"
import ArchiveErrorNotice from "./ArchiveErrorNotice"
import BrowserGradingSummary from "./BrowserGradingSummary"
import ExerciseEditor from "./ExerciseEditor"
import GradingFeedback from "./GradingFeedback"
import ModelSolution from "./ModelSolution"
import SourceFiles from "./SourceFiles"
import ViewSubmission from "./ViewSubmission"

interface Props {
  state: ExerciseIframeState | null
  setState: (updater: (state: ExerciseIframeState | null) => ExerciseIframeState | null) => void
  setAnswerFiles: (files: ExerciseFile[]) => void
  recordBrowserTestRun: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  allowSendingAnyway: (files: ExerciseFile[]) => void
  focusFirstInvalidRequest: number
  sendFileUploadMessage: (file: File) => void
  requestRepositoryExercises: () => void
  fileUploadResponse: UploadResultMessage | null
  archiveError: AnswerArchiveError | null
  retryArchiveOperation: () => void
}

export const StateRenderer: React.FC<React.PropsWithChildren<Props>> = ({
  state,
  setState,
  setAnswerFiles,
  recordBrowserTestRun,
  allowSendingAnyway,
  focusFirstInvalidRequest,
  requestRepositoryExercises,
  sendFileUploadMessage,
  fileUploadResponse,
  archiveError,
  retryArchiveOperation,
}) => {
  const { t } = useTranslation()
  const archiveErrorMessage = (error: AnswerArchiveError) =>
    error === "load"
      ? t("answer-load-failed")
      : error === "save"
        ? t("answer-save-failed")
        : t("model-solution-load-failed")
  const modelSolutionLoadFailed = archiveError === "model-solution"

  if (!state) {
    return archiveError === null ? (
      <>{t("waiting-for-content")}</>
    ) : (
      <ArchiveErrorNotice
        message={archiveErrorMessage(archiveError)}
        onRetry={retryArchiveOperation}
      />
    )
  }

  if (state.view_type === "exercise-editor") {
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        <ExerciseEditor
          state={state}
          setState={setState}
          requestRepositoryExercises={requestRepositoryExercises}
        />
      </div>
    )
  } else if (state.view_type === "answer-exercise") {
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        {/* Only the browser editor packs and uploads on its own; an editor-mode upload is manual
            and AnswerEditorExercise reports its own result. */}
        {archiveError !== null && state.public_spec.type === "browser" && (
          <ArchiveErrorNotice
            message={archiveErrorMessage(archiveError)}
            onRetry={retryArchiveOperation}
          />
        )}
        <AnswerExercise
          publicSpec={state.public_spec}
          files={state.editor_files}
          startingFiles={state.starting_files}
          onFilesChange={setAnswerFiles}
          sendGate={sendGateStatus(state)}
          onTestRunFinished={recordBrowserTestRun}
          onAllowSendingAnyway={allowSendingAnyway}
          focusFirstInvalidRequest={focusFirstInvalidRequest}
          sendFileUploadMessage={sendFileUploadMessage}
          fileUploadResponse={fileUploadResponse}
        />
      </div>
    )
  } else if (state.view_type === "view-submission") {
    if (state.public_spec.type === "browser" && state.submitted_files.length > 0) {
      return (
        <div id={EXERCISE_SERVICE_CONTENT_ID}>
          <BrowserGradingSummary grading={state.grading} />
          <SourceFiles files={state.submitted_files} publicSpec={state.public_spec} />
          <GradingFeedback grading={state.grading} showMessage={false} />
          <ModelSolution
            state={state}
            loadFailed={modelSolutionLoadFailed}
            onRetry={retryArchiveOperation}
          />
        </div>
      )
    }
    // An editor-mode answer, or one whose archive could not be read.
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        <ViewSubmission state={state} />
        <ModelSolution
          state={state}
          loadFailed={modelSolutionLoadFailed}
          onRetry={retryArchiveOperation}
        />
      </div>
    )
  }

  return <>{t("waiting-for-content")}</>
}

export default withErrorBoundary(withNoSsr(StateRenderer))
