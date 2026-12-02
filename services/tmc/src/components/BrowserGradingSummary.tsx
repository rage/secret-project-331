import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import { Infobox } from "@/shared-module/components/components/Infobox"
import type { ExerciseTaskGradingResult } from "@/util/exerciseServiceApi"
import { feedbackMessage } from "@/util/gradingFeedback"

const boxCss = css`
  margin-bottom: var(--space-4);
`

const paragraphCss = css`
  margin: 0;

  & + & {
    margin-top: var(--space-2);
  }
`

/**
 * The outcome of a sent browser answer: its score, or why grading failed. Pending grading is
 * shown by the host's exercise status banner.
 */
const BrowserGradingSummary: React.FC<{ grading: ExerciseTaskGradingResult | null }> = ({
  grading,
}) => {
  const { t } = useTranslation()
  if (grading === null || grading.grading_progress === "Pending") {
    return null
  }
  const message = feedbackMessage(t, grading)
  // A grading that could not run has no score to report, only its reason.
  if (grading.grading_progress === "Failed") {
    return (
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      <Infobox className={boxCss} tone="warning" announce>
        <p className={paragraphCss}>{message ?? t("feedback-generic-error")}</p>
      </Infobox>
    )
  }
  const passed = grading.score_maximum > 0 && grading.score_given >= grading.score_maximum
  const scores = { score: grading.score_given, max: grading.score_maximum }
  return (
    // oxlint-disable-next-line i18next/no-literal-string -- tone names
    <Infobox className={boxCss} tone={passed ? "success" : "warning"} announce>
      <p className={paragraphCss}>
        {passed ? t("submit-result-passed", scores) : t("submit-result-failed", scores)}
      </p>
      {message !== null && <p className={paragraphCss}>{message}</p>}
    </Infobox>
  )
}

export default BrowserGradingSummary
