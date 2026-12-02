import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import { Disclosure } from "@/shared-module/components/components/Disclosure"
import type { ExerciseTaskGradingResult } from "@/util/exerciseServiceApi"
import { feedbackMessage, parseFeedback } from "@/util/gradingFeedback"

import { TestResultList } from "./AnswerBrowserExercise/components/TestResultCard"
import { monospaceBlockCss } from "./AnswerBrowserExercise/styles"
import { formatLogsForDisplay } from "./AnswerBrowserExercise/utils"
import { sectionCss, sectionHeadingCss } from "./sectionStyles"

const countCss = css`
  margin: 0 0 var(--space-3);
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
`

const styleErrorListCss = css`
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
`

interface Props {
  grading: ExerciseTaskGradingResult | null
  /** Show the grading's message too, for views that do not show it elsewhere. */
  showMessage: boolean
}

/** Per-test results, style check errors and run logs of a grading, for students and teachers. */
const GradingFeedback: React.FC<Props> = ({ grading, showMessage }) => {
  const { t } = useTranslation()
  if (grading === null) {
    return null
  }
  const feedback = parseFeedback(grading.feedback_json)
  const message = showMessage ? feedbackMessage(t, grading) : null
  const styleErrors = Object.entries(feedback?.validations?.validation_errors ?? {})
  const logs = Object.entries(feedback?.run?.logs ?? {}).filter(([, log]) => log.trim() !== "")
  const testResults = feedback?.run?.testResults ?? []
  if (
    message === null &&
    testResults.length === 0 &&
    styleErrors.length === 0 &&
    logs.length === 0
  ) {
    return null
  }
  const passedCount = testResults.filter((result) => result.successful).length
  return (
    <>
      {message !== null && <p>{message}</p>}
      {testResults.length > 0 && (
        <section className={sectionCss}>
          <h3 className={sectionHeadingCss}>{t("test-results")}</h3>
          <p className={countCss}>
            {t("tests-passed-count", { passed: passedCount, total: testResults.length })}
          </p>
          <TestResultList results={testResults} />
        </section>
      )}
      {styleErrors.length > 0 && (
        <section className={sectionCss}>
          <h3 className={sectionHeadingCss}>{t("code-style-errors")}</h3>
          {styleErrors.map(([file, errors]) => (
            <div key={file}>
              <strong>{file}</strong>
              <ul className={styleErrorListCss}>
                {errors.map((error, i) => (
                  // oxlint-disable-next-line i18next/no-literal-string -- file position
                  <li
                    key={i}
                  >{`${error.line.toString()}:${error.column.toString()} ${error.message}`}</li>
                ))}
              </ul>
            </div>
          ))}
        </section>
      )}
      {logs.length > 0 && (
        <div className={sectionCss}>
          <Disclosure title={t("test-logs")}>
            <pre className={monospaceBlockCss}>
              {formatLogsForDisplay(Object.fromEntries(logs))}
            </pre>
          </Disclosure>
        </div>
      )}
    </>
  )
}

export default GradingFeedback
