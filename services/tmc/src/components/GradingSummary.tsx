import { css } from "@emotion/css"
import type { TFunction } from "i18next"
import { useTranslation } from "react-i18next"

import { Infobox } from "@/shared-module/components/components/Infobox"
import { Spinner } from "@/shared-module/components/components/Spinner"
import type { ExerciseTaskGradingResult } from "@/util/exerciseServiceApi"
import {
  feedbackMessage,
  type GradingFeedbackKey,
  type ParsedFeedback,
  parseFeedback,
} from "@/util/gradingFeedback"

import { infoboxParagraphCss } from "./AnswerBrowserExercise/styles"

const boxCss = css`
  margin-bottom: var(--space-4);
`

/** The neutral Infobox's look, with a spinner in place of its icon. */
const pendingCss = css`
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  margin-bottom: var(--space-4);
  padding: 0.875rem 1rem;
  border-left: 3px solid var(--color-gray-400);
  border-radius: 0 var(--surface-radius) var(--surface-radius) 0;
  background: var(--color-gray-50);
`

/** Feedback keys whose reason leads the result box, so it is not repeated after it. */
const LEADING_FEEDBACK_KEYS: ReadonlySet<GradingFeedbackKey> = new Set([
  "timed_out",
  "style_check_failed",
])

/** Where the answer was written decides how the student fixes it. */
export type AnswerSource = "browser" | "vscode"

/** Whether the graded answer earned every point. */
export function hasFullPoints(grading: ExerciseTaskGradingResult): boolean {
  return grading.score_maximum > 0 && grading.score_given >= grading.score_maximum
}

/** What the student can do about a result that did not give full points. */
function advice(t: TFunction, feedback: ParsedFeedback | null, source: AnswerSource): string {
  if (feedback?.feedbackKey === "style_check_failed") {
    return source === "vscode" ? t("advice-style-vscode") : t("advice-style-try-again")
  }
  const fix = source === "vscode" ? t("advice-vscode") : t("advice-try-again")
  return feedback?.feedbackKey === "timed_out" ? `${t("advice-infinite-loop")} ${fix}` : fix
}

/** The first sentence of a graded result: its reason when it has one the student must know. */
function lead(t: TFunction, feedback: ParsedFeedback | null, passed: boolean): string {
  if (feedback?.feedbackKey === "timed_out") {
    return feedback.timeLimitSeconds === null
      ? t("feedback-timed-out")
      : t("feedback-timed-out-limit", { seconds: feedback.timeLimitSeconds })
  }
  if (feedback?.feedbackKey === "style_check_failed") {
    const tests = feedback.run?.testResults ?? []
    return tests.length > 0 && tests.every((test) => test.successful)
      ? t("result-style-failed-tests-passed")
      : t("result-style-failed")
  }
  return passed ? t("result-all-passed") : t("result-some-failed")
}

/**
 * The outcome of a sent answer, shown after its files in the submission view: its score, why
 * grading failed, or that grading is still going on. The host refreshes the view once grading ends.
 */
const GradingSummary: React.FC<{
  grading: ExerciseTaskGradingResult | null
  source: AnswerSource
}> = ({ grading, source }) => {
  const { t } = useTranslation()
  if (grading === null) {
    return null
  }
  if (grading.grading_progress === "Pending") {
    return (
      <div className={pendingCss} role="status">
        <Spinner size="sm" />
        <span>{t("grading-pending")}</span>
      </div>
    )
  }
  const feedback = parseFeedback(grading.feedback_json)
  // A grading that could not run has no score to report, only its reason.
  if (grading.grading_progress === "Failed") {
    return (
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      <Infobox className={boxCss} tone="warning" announce>
        <p className={infoboxParagraphCss}>
          {feedbackMessage(t, grading) ?? t("feedback-generic-error")}
        </p>
        {feedback?.feedbackKey === "sandbox_busy" && (
          <p className={infoboxParagraphCss}>
            {source === "vscode" ? t("grading-busy-advice-vscode") : t("grading-busy-advice")}
          </p>
        )}
      </Infobox>
    )
  }
  const passed = hasFullPoints(grading)
  const sentences = [
    lead(t, feedback, passed),
    t("result-points", { score: grading.score_given, max: grading.score_maximum }),
    ...(passed ? [] : [advice(t, feedback, source)]),
  ]
  // An English feedback text without a key is the host's to show.
  const key = feedback?.feedbackKey ?? null
  const otherReason =
    key === null || LEADING_FEEDBACK_KEYS.has(key) ? null : feedbackMessage(t, grading)
  return (
    // oxlint-disable-next-line i18next/no-literal-string -- tone names
    <Infobox className={boxCss} tone={passed ? "success" : "warning"} announce>
      <p className={infoboxParagraphCss}>{sentences.join(" ")}</p>
      {otherReason !== null && <p className={infoboxParagraphCss}>{otherReason}</p>}
    </Infobox>
  )
}

export default GradingSummary
