import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { AnswerArchiveError } from "@/hooks/useIframeProtocol"
import { usePasteLink } from "@/hooks/usePasteLink"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { LoadingRegion } from "@/shared-module/components/components/LoadingRegion"
import type { OpenDialogOptions } from "@/shared-module/exercise-client/client/parentDialog"
import { EXERCISE_SERVICE_CONTENT_ID } from "@/shared-module/exercise-protocol/core/constants"
import withErrorBoundary from "@/shared-module/exercise-react/react/components/withErrorBoundary"
import withNoSsr from "@/shared-module/exercise-react/react/components/withNoSsr"
import type { PasteLink } from "@/util/paste"
import { type BrowserTestOutcome, sendGateStatus } from "@/util/sendGate"
import type { AnswerActivity, ExerciseFile, ExerciseIframeState } from "@/util/stateInterfaces"

import AnswerExercise from "./AnswerExercise"
import ArchiveErrorNotice from "./ArchiveErrorNotice"
import ExerciseEditor from "./ExerciseEditor"
import ViewSubmission from "./ViewSubmission"

// The held height can be a long graded view; the spinner stays where the student is looking.
const loadingCss = css`
  align-items: flex-start;
`

const loadErrorCss = css`
  margin-bottom: var(--space-4);
`

interface Props {
  state: ExerciseIframeState | null
  setState: (updater: (state: ExerciseIframeState | null) => ExerciseIframeState | null) => void
  setAnswerFiles: (files: ExerciseFile[]) => void
  recordBrowserTestRun: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  allowSendingAnyway: (files: ExerciseFile[]) => void
  setAnswerActivity: (activity: AnswerActivity | null) => void
  focusFirstInvalidRequest: number
  requestRepositoryExercises: () => void
  createPaste: () => Promise<PasteLink>
  removePaste: (pasteId: string) => Promise<void>
  /** Asks the parent to download an answer file, by its id. */
  downloadAnswer: (fileId: string) => void
  /** Asks the parent to show a dialog, which unlike one in the iframe is never cut off. */
  openParentDialog: (options: OpenDialogOptions) => Promise<boolean>
  archiveError: AnswerArchiveError | null
  retryArchiveOperation: () => void
  /** Height in px of the view being replaced, which the loading view keeps. */
  loadingMinHeight: number | undefined
}

export const StateRenderer: React.FC<React.PropsWithChildren<Props>> = ({
  state,
  setState,
  setAnswerFiles,
  recordBrowserTestRun,
  allowSendingAnyway,
  setAnswerActivity,
  focusFirstInvalidRequest,
  requestRepositoryExercises,
  createPaste,
  removePaste,
  downloadAnswer,
  openParentDialog,
  archiveError,
  retryArchiveOperation,
  loadingMinHeight,
}) => {
  const { t } = useTranslation()
  const pasteLink = usePasteLink(createPaste, removePaste)

  if (!state) {
    return archiveError === null ? (
      // The parent says the exercise is loading; a caption here would say it twice.
      <LoadingRegion
        className={loadingCss}
        label={t("waiting-for-content")}
        {...includeIf(loadingMinHeight !== undefined, { minHeight: loadingMinHeight })}
      />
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
    // Only the browser editor packs and uploads, so only it can fail to.
    const isBrowser = state.public_spec.type === "browser"
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        {archiveError === "load" && isBrowser && (
          <ArchiveErrorNotice
            className={loadErrorCss}
            error={archiveError}
            onRetry={retryArchiveOperation}
          />
        )}
        <AnswerExercise
          publicSpec={state.public_spec}
          files={state.editor_files}
          startingFiles={state.starting_files}
          onFilesChange={setAnswerFiles}
          sendGate={sendGateStatus(state)}
          isSubmitAvailable={archiveError !== "load"}
          onTestRunFinished={recordBrowserTestRun}
          onAllowSendingAnyway={allowSendingAnyway}
          onActivityChange={setAnswerActivity}
          focusFirstInvalidRequest={focusFirstInvalidRequest}
          pasteHelp={
            state.can_create_paste
              ? {
                  hasLoadFailed: archiveError === "load",
                  pasteLink,
                }
              : null
          }
          openParentDialog={openParentDialog}
        />
      </div>
    )
  } else if (state.view_type === "view-submission") {
    return (
      <div id={EXERCISE_SERVICE_CONTENT_ID}>
        <ViewSubmission
          state={state}
          modelSolutionLoadFailed={archiveError === "model-solution"}
          onRetryModelSolution={retryArchiveOperation}
          createPaste={createPaste}
          removePaste={removePaste}
          downloadAnswer={downloadAnswer}
        />
      </div>
    )
  }

  return <>{t("waiting-for-content")}</>
}

export default withErrorBoundary(withNoSsr(StateRenderer))
