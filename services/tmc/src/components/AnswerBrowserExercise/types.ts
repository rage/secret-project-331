import type { BrowserTestOutcome, SendGateStatus } from "@/util/sendGate"
import type { ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

export interface AnswerBrowserExerciseProps {
  publicSpec: PublicSpec
  initialState: ExerciseFile[]
  /** What Reset restores: the exercise's starting code. Null hides Reset. */
  startingFiles: ExerciseFile[] | null
  onFilesChange: (files: ExerciseFile[]) => void
  /** Whether the current files may be sent, as the parent is told. */
  sendGate: SendGateStatus
  /** Called when a test run ends, with the files it tested. */
  onTestRunFinished: (files: ExerciseFile[], outcome: BrowserTestOutcome) => void
  /** Called when the student chooses to send these files although their tests failed. */
  onAllowSendingAnyway: (files: ExerciseFile[]) => void
  /** Changes when the parent asks to focus what blocks sending: the Test button. */
  focusTestButtonRequest: number
}
