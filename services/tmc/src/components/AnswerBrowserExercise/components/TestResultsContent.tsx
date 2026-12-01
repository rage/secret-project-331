import { css, cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"
import type { SendGateStatus } from "@/util/sendGate"

import {
  summarizeTestResults,
  testProblemMessageKey,
  type TestRunReport,
} from "../hooks/useTestRun"
import { hintCss, monospaceBlockCss } from "../styles"
import { TestResultList } from "./TestResultCard"

const summaryCss = css`
  margin-bottom: var(--space-4);
`

const outdatedCss = css`
  opacity: 0.6;
`

const textCss = css`
  margin: 0;
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
`

const sendAnywayCss = css`
  margin-top: var(--space-4);
`

interface TestResultsContentProps {
  report: TestRunReport
  /** The code has changed since these tests ran. */
  isOutdated: boolean
  sendGate: SendGateStatus
  onAllowSendingAnyway: () => void
}

export const TestResultsContent: React.FC<TestResultsContentProps> = ({
  report,
  isOutdated,
  sendGate,
  onAllowSendingAnyway,
}) => {
  const { t } = useTranslation()

  if (report.results === null) {
    const { problem } = report
    return (
      <>
        <p className={textCss}>{t(testProblemMessageKey(problem))}</p>
        {problem.kind === "could-not-run" && (
          <Disclosure variant="plain" title={t("technical-details")}>
            <pre className={monospaceBlockCss}>{problem.detail}</pre>
          </Disclosure>
        )}
      </>
    )
  }

  const results = report.results.testResults
  const { passed, total, allPassed } = summarizeTestResults(results)
  return (
    <>
      {isOutdated ? (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox className={summaryCss} tone="neutral">
          {t("tests-outdated")}
        </Infobox>
      ) : (
        // oxlint-disable-next-line i18next/no-literal-string -- tone names
        <Infobox className={summaryCss} tone={allPassed ? "success" : "warning"}>
          {allPassed ? t("tests-all-passed") : t("tests-some-failed", { passed, total })}
        </Infobox>
      )}
      <div className={cx(isOutdated && outdatedCss)}>
        <TestResultList results={results} />
      </div>
      {!isOutdated && !allPassed && sendGate !== "untested" && (
        <div className={sendAnywayCss}>
          {sendGate === "tests-failed" ? (
            <Button variant="tertiary" size="small" onPress={onAllowSendingAnyway}>
              {t("allow-sending-unfinished")}
            </Button>
          ) : (
            <p className={hintCss}>{t("sending-unfinished-allowed")}</p>
          )}
        </div>
      )}
    </>
  )
}
