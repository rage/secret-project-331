"use client"

import type { TFunction } from "i18next"
import { useSyncExternalStore } from "react"
import { useTranslation } from "react-i18next"

import type { AnswerProofSolver, AnswerProofStatus } from "@/utils/course-material/answerProof"

interface AnswerProofStatusLineProps {
  solver: AnswerProofSolver
  /** Whether a submit or paste is waiting for the solve to finish. */
  isAnswerWaiting: boolean
}

/**
 * Says why sending an answer takes a while. A short wait shows a neutral line only while the
 * student waits; a long one is explained, with an estimate, as soon as solving starts. Stays
 * mounted so screen readers announce the text when it appears.
 */
const AnswerProofStatusLine: React.FC<AnswerProofStatusLineProps> = ({
  solver,
  isAnswerWaiting,
}) => {
  const { t } = useTranslation()
  const status = useSyncExternalStore(solver.subscribe, solver.getStatus, solver.getStatus)
  return (
    <p role="status" aria-live="polite">
      {statusMessage(status, isAnswerWaiting, t)}
    </p>
  )
}

/** What to tell the student about the proof of work, or null when there is nothing to say. */
function statusMessage(
  status: AnswerProofStatus,
  isAnswerWaiting: boolean,
  t: TFunction,
): string | null {
  if (status.isOutOfTime) {
    return status.reason === "user"
      ? t("answer-proof-wait-to-send")
      : t("answer-proof-try-again-later")
  }
  if (!status.isSolving || status.slowdown === "none") {
    return null
  }
  if (status.slowdown === "strong" && status.reason === "user") {
    return t("answer-proof-slowdown-user", { count: status.estimatedSeconds ?? 1 })
  }
  if (status.slowdown === "strong" && status.reason === "surge") {
    return t("answer-proof-slowdown-surge")
  }
  return isAnswerWaiting ? t("answer-proof-preparing") : null
}

export default AnswerProofStatusLine
