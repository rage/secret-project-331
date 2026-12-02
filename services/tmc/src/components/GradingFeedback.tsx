import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import { Disclosure } from "@/shared-module/components/components/Disclosure"
import type { StyleValidationError } from "@/tmc/cli"
import type { ExerciseTaskGradingResult } from "@/util/exerciseServiceApi"
import { parseFeedback } from "@/util/gradingFeedback"
import { styleCheckName, styleErrorMessageKey } from "@/util/styleErrors"

import { TestResultList } from "./AnswerBrowserExercise/components/TestResultCard"
import { monospaceBlockCss } from "./AnswerBrowserExercise/styles"
import { formatLogsForDisplay } from "./AnswerBrowserExercise/utils"
import { sectionCss, sectionHeadingCss } from "./sectionStyles"

const countCss = css`
  margin: 0 0 var(--space-3);
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
`

const styleFileCss = css`
  margin: 0 0 var(--space-1);
  font-size: var(--font-size-1);
  font-weight: 600;
  overflow-wrap: anywhere;
`

const styleErrorListCss = css`
  margin: 0 0 var(--space-3);
  padding-left: var(--space-4-5);
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
`

const styleOriginalCss = css`
  color: var(--color-gray-600);
`

const passedTestsCss = css`
  margin-top: var(--space-2);
`

/** One style error: where it is and what to fix, with the checker's own words for searching. */
const StyleErrorItem: React.FC<{ error: StyleValidationError }> = ({ error }) => {
  const { t } = useTranslation()
  const messageKey = styleErrorMessageKey(error)
  return (
    <li>
      {t("style-error-position", { line: error.line, column: error.column })}{" "}
      {messageKey === null ? (
        error.message
      ) : (
        <>
          {t(messageKey)}{" "}
          <span className={styleOriginalCss}>
            ({styleCheckName(error.source_name)} {error.message})
          </span>
        </>
      )}
    </li>
  )
}

/** Style check errors, per-test results and run logs of a grading, for students and teachers. */
const GradingFeedback: React.FC<{ grading: ExerciseTaskGradingResult | null }> = ({ grading }) => {
  const { t } = useTranslation()
  if (grading === null) {
    return null
  }
  const feedback = parseFeedback(grading.feedback_json)
  const styleErrors = Object.entries(feedback?.validations?.validation_errors ?? {})
  const logs = Object.entries(feedback?.run?.logs ?? {}).filter(([, log]) => log.trim() !== "")
  const testResults = feedback?.run?.testResults ?? []
  const passedCount = testResults.filter((result) => result.successful).length
  return (
    <>
      {styleErrors.length > 0 && (
        <section className={sectionCss}>
          <h3 className={sectionHeadingCss}>{t("code-style-errors")}</h3>
          {styleErrors.map(([file, errors]) => (
            <div key={file}>
              <p className={styleFileCss}>{file}</p>
              <ul className={styleErrorListCss}>
                {errors.map((error, i) => (
                  <StyleErrorItem key={i} error={error} />
                ))}
              </ul>
            </div>
          ))}
        </section>
      )}
      {testResults.length > 0 && (
        <section className={sectionCss}>
          <h3 className={sectionHeadingCss}>{t("test-results")}</h3>
          {passedCount === testResults.length ? (
            // Foldable, so the student can bring what follows closer on a phone.
            <Disclosure
              className={passedTestsCss}
              variant="plain"
              title={t("tests-count", { total: testResults.length })}
              defaultExpanded
            >
              <TestResultList results={testResults} />
            </Disclosure>
          ) : (
            <>
              <p className={countCss}>
                {t("tests-passed-count", { passed: passedCount, total: testResults.length })}
              </p>
              <TestResultList results={testResults} />
            </>
          )}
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
