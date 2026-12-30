import { css } from "@emotion/css"
import React, { useLayoutEffect, useRef } from "react"

// oxlint-disable-next-line import/no-named-as-default -- default is the HOC-wrapped StateRenderer; same-name import intended
import StateRenderer from "@/components/StateRenderer"
import { useIframeProtocol } from "@/hooks/useIframeProtocol"
import HeightTrackingContainer from "@/shared-module/exercise-react/react/components/HeightTrackingContainer"

/** Width of the exercise editor view when the parent gives none. */
const DEFAULT_EDITOR_MAX_WIDTH_PX = 500

export interface IframeViewProps {
  /**
   * Max content width in px the parent asked for. Bounds the editor and submission views; the
   * answer view is unconstrained, and so is a submission when the parent sets no width.
   */
  maxWidth: number | undefined
}

const IframeView: React.FC<IframeViewProps> = ({ maxWidth }) => {
  const {
    port,
    state,
    createPaste,
    removePaste,
    downloadAnswer,
    openParentDialog,
    archiveError,
    retryArchiveOperation,
    setStateAndSend,
    setAnswerFiles,
    recordBrowserTestRun,
    allowSendingAnyway,
    setAnswerActivity,
    focusFirstInvalidRequest,
    requestRepositoryExercises,
  } = useIframeProtocol()

  // Held by the loading view, so a switch between views changes the height once, not twice.
  const contentRef = useRef<HTMLDivElement>(null)
  const lastContentHeightRef = useRef<number | undefined>(undefined)
  useLayoutEffect(() => {
    if (state !== null && contentRef.current) {
      lastContentHeightRef.current = contentRef.current.offsetHeight
    }
  })

  const contentMaxWidth =
    state?.view_type === "answer-exercise"
      ? undefined
      : state?.view_type === "view-submission"
        ? maxWidth
        : (maxWidth ?? DEFAULT_EDITOR_MAX_WIDTH_PX)
  return (
    <HeightTrackingContainer port={port}>
      <div
        ref={contentRef}
        className={css`
          width: 100%;
          ${contentMaxWidth !== undefined ? `max-width: ${contentMaxWidth}px;` : ""}
          margin: 0 auto;
        `}
      >
        <StateRenderer
          setState={setStateAndSend}
          setAnswerFiles={setAnswerFiles}
          state={state}
          recordBrowserTestRun={recordBrowserTestRun}
          allowSendingAnyway={allowSendingAnyway}
          setAnswerActivity={setAnswerActivity}
          focusFirstInvalidRequest={focusFirstInvalidRequest}
          archiveError={archiveError}
          retryArchiveOperation={retryArchiveOperation}
          loadingMinHeight={lastContentHeightRef.current}
          requestRepositoryExercises={requestRepositoryExercises}
          createPaste={createPaste}
          removePaste={removePaste}
          downloadAnswer={downloadAnswer}
          openParentDialog={openParentDialog}
        />
      </div>
    </HeightTrackingContainer>
  )
}

export default IframeView
