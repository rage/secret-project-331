import React from "react"

import type { UploadResultMessage } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import type { BrowserTestOutcome, SendGateStatus } from "@/util/sendGate"
import type { ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

import AnswerBrowserExercise from "./AnswerBrowserExercise"
import AnswerEditorExercise from "./AnswerEditorExercise"

interface Props {
  publicSpec: PublicSpec
  /** The browser editor's files; ignored by an editor-mode exercise. */
  files: ExerciseFile[]
  /** What the browser editor's Reset restores, null for no Reset. */
  startingFiles: ExerciseFile[] | null
  onFilesChange: (files: ExerciseFile[]) => void
  sendGate: SendGateStatus
  onTestRunFinished: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  onAllowSendingAnyway: (files: ExerciseFile[]) => void
  focusFirstInvalidRequest: number
  sendFileUploadMessage: (file: File) => void
  fileUploadResponse: UploadResultMessage | null
}

const AnswerExercise: React.FC<React.PropsWithChildren<Props>> = ({
  publicSpec,
  files,
  startingFiles,
  onFilesChange,
  sendGate,
  onTestRunFinished,
  onAllowSendingAnyway,
  focusFirstInvalidRequest,
  sendFileUploadMessage,
  fileUploadResponse,
}) => {
  if (publicSpec.type === "browser") {
    return (
      <AnswerBrowserExercise
        publicSpec={publicSpec}
        initialState={files}
        startingFiles={startingFiles}
        onFilesChange={onFilesChange}
        sendGate={sendGate}
        onTestRunFinished={onTestRunFinished}
        onAllowSendingAnyway={onAllowSendingAnyway}
        focusTestButtonRequest={focusFirstInvalidRequest}
      />
    )
  }
  return (
    <AnswerEditorExercise
      publicSpec={publicSpec}
      sendFileUploadMessage={sendFileUploadMessage}
      fileUploadResponse={fileUploadResponse}
    />
  )
}

export default AnswerExercise
