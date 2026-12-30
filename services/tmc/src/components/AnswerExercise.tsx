import React from "react"

import type { OpenDialogOptions } from "@/shared-module/exercise-client/client/parentDialog"
import type { BrowserTestOutcome, SendGateStatus } from "@/util/sendGate"
import type { AnswerActivity, ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

import AnswerBrowserExercise from "./AnswerBrowserExercise"
import AnswerEditorExercise from "./AnswerEditorExercise"
import type { PasteHelpProps } from "./PasteHelp"

interface Props {
  publicSpec: PublicSpec
  /** The browser editor's files; ignored by an editor-mode exercise. */
  files: ExerciseFile[]
  /** What the browser editor's Reset restores, null for no Reset. */
  startingFiles: ExerciseFile[] | null
  onFilesChange: (files: ExerciseFile[]) => void
  sendGate: SendGateStatus
  isSubmitAvailable: boolean
  onTestRunFinished: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  onAllowSendingAnyway: (files: ExerciseFile[]) => void
  onActivityChange: (activity: AnswerActivity | null) => void
  focusFirstInvalidRequest: number
  /** Null when the host cannot make pastes. */
  pasteHelp: PasteHelpProps | null
  /** Asks the parent to show a dialog, which unlike one in the iframe is never cut off. */
  openParentDialog: (options: OpenDialogOptions) => Promise<boolean>
}

const AnswerExercise: React.FC<React.PropsWithChildren<Props>> = ({
  publicSpec,
  files,
  startingFiles,
  onFilesChange,
  sendGate,
  isSubmitAvailable,
  onTestRunFinished,
  onAllowSendingAnyway,
  onActivityChange,
  focusFirstInvalidRequest,
  pasteHelp,
  openParentDialog,
}) => {
  if (publicSpec.type === "browser") {
    return (
      <AnswerBrowserExercise
        publicSpec={publicSpec}
        initialState={files}
        startingFiles={startingFiles}
        onFilesChange={onFilesChange}
        sendGate={sendGate}
        isSubmitAvailable={isSubmitAvailable}
        onTestRunFinished={onTestRunFinished}
        onAllowSendingAnyway={onAllowSendingAnyway}
        onActivityChange={onActivityChange}
        focusTestButtonRequest={focusFirstInvalidRequest}
        pasteHelp={pasteHelp}
        openParentDialog={openParentDialog}
      />
    )
  }
  return <AnswerEditorExercise />
}

export default AnswerExercise
