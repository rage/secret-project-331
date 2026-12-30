import type { PasteHelpProps } from "@/components/PasteHelp"
import type { OpenDialogOptions } from "@/shared-module/exercise-client/client/parentDialog"
import type { BrowserTestOutcome, SendGateStatus } from "@/util/sendGate"
import type { AnswerActivity, ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

export interface AnswerBrowserExerciseProps {
  publicSpec: PublicSpec
  initialState: ExerciseFile[]
  /** What Reset restores: the exercise's starting code. Null hides Reset. */
  startingFiles: ExerciseFile[] | null
  onFilesChange: (files: ExerciseFile[]) => void
  /** Whether the current files may be sent, as the parent is told. */
  sendGate: SendGateStatus
  /** Whether the parent's Submit button is available apart from the tests (see `sendGate`). */
  isSubmitAvailable: boolean
  /** Called when a test run ends, with the files it tested. */
  onTestRunFinished: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  /** Called when the student chooses to send these files although their tests failed. */
  onAllowSendingAnyway: (files: ExerciseFile[]) => void
  /** Called when the editor starts or stops loading, running or testing. */
  onActivityChange: (activity: AnswerActivity | null) => void
  /** Changes when the parent asks to focus what blocks sending: the Test button. */
  focusTestButtonRequest: number
  /** Offered with failing tests; null when the host cannot make pastes. */
  pasteHelp: PasteHelpProps | null
  /** Asks the parent to show a dialog, which unlike one in the iframe is never cut off. */
  openParentDialog: (options: OpenDialogOptions) => Promise<boolean>
}
