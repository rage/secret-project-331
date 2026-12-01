import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { AnswerArchiveError } from "@/hooks/useIframeProtocol"
import { Button } from "@/shared-module/components/components/Button"
import { Infobox } from "@/shared-module/components/components/Infobox"
import { EXERCISE_SERVICE_CONTENT_ID } from "@/shared-module/exercise-protocol/core/constants"
import type { UploadResultMessage } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import withErrorBoundary from "@/shared-module/exercise-react/react/components/withErrorBoundary"
import withNoSsr from "@/shared-module/exercise-react/react/components/withNoSsr"
import { type BrowserTestOutcome, sendGateStatus } from "@/util/sendGate"
import type { ExerciseFile, ExerciseIframeState } from "@/util/stateInterfaces"

import AnswerExercise from "./AnswerExercise"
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

const ArchiveErrorNotice: React.FC<{ error: AnswerArchiveError; onRetry: () => void }> = ({
  error,
  onRetry,
}) => {
  const { t } = useTranslation()
  return (
    <Infobox
      className={css`
        margin-bottom: var(--space-4);
      `}
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      tone="warning"
      announce
    >
      <p
        className={css`
          margin: 0 0 var(--space-3);
        `}
      >
        {error === "load" ? t("answer-load-failed") : t("answer-save-failed")}
      </p>
      <Button variant="secondary" size="small" onPress={onRetry}>
        {t("try-again")}
      </Button>
    </Infobox>
  )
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

  if (!state) {
    return archiveError === null ? (
      <>{t("waiting-for-content")}</>
    ) : (
      <ArchiveErrorNotice error={archiveError} onRetry={retryArchiveOperation} />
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
          <ArchiveErrorNotice error={archiveError} onRetry={retryArchiveOperation} />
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
          <ModelSolution state={state} />
        </div>
      )
    }
    // An editor-mode answer, or one whose archive could not be read.
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        <ViewSubmission state={state} />
        <ModelSolution state={state} />
      </div>
    )
  }

  return <>{t("waiting-for-content")}</>
}

export default withErrorBoundary(withNoSsr(StateRenderer))
