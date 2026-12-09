import { css } from "@emotion/css"
import React, { useEffect, useRef } from "react"
import { useTranslation } from "react-i18next"

import PasteHelp, { type PasteHelpProps } from "@/components/PasteHelp"
import { Button } from "@/shared-module/components/components/Button"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"
import type { SendGateStatus } from "@/util/sendGate"

import {
  summarizeTestResults,
  type TestRunReport,
  testProblemMessageKey,
} from "../hooks/useTestRun"
import { infoboxParagraphCss, monospaceBlockCss, stateHintCss, wrappingButtonCss } from "../styles"
import { TestResultList } from "./TestResultCard"

const summaryCss = css`
  margin-bottom: var(--space-4);
`

const resultsDisclosureCss = css`
  margin-top: var(--space-2);
`

const sendAnywayCss = css`
  margin-top: var(--space-3-5);
`

const confirmationCss = css`
  margin-bottom: var(--space-4);

  &:focus {
    outline: none;
  }
`

interface TestResultsContentProps {
  report: TestRunReport
  /** The code has changed since these tests ran. */
  isOutdated: boolean
  sendGate: SendGateStatus
  /**
   * Whether the parent's Submit button is available apart from the tests. While it is not (the
   * answer is being saved, or saving failed), passed tests do not tell the student to press it.
   */
  isSubmitAvailable: boolean
  onAllowSendingAnyway: () => void
  /** Offered below failing tests; null or absent when the host cannot make pastes. */
  pasteHelp?: PasteHelpProps | null
}

export const TestResultsContent: React.FC<TestResultsContentProps> = ({
  report,
  isOutdated,
  sendGate,
  isSubmitAvailable,
  onAllowSendingAnyway,
  pasteHelp = null,
}) => {
  const { t } = useTranslation()
  const confirmationRef = useRef<HTMLDivElement>(null)
  const allowPressedRef = useRef(false)
  // The pressed button is gone once sending is allowed; focus moves to what replaced it.
  useEffect(() => {
    if (allowPressedRef.current && sendGate === "open") {
      allowPressedRef.current = false
      confirmationRef.current?.focus()
    }
  }, [sendGate])

  /** The choice to send anyway, confirmed in place of the advice to fix the code. */
  const sendingAllowed = (summary: string) => (
    <div ref={confirmationRef} tabIndex={-1} className={confirmationCss}>
      {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
      <Infobox tone="info">
        <p className={infoboxParagraphCss}>{summary}</p>
        <p className={infoboxParagraphCss}>{t("sending-unfinished-allowed")}</p>
      </Infobox>
    </div>
  )

  /** Says what sending anyway does before the student chooses it. */
  const sendAnyway = (
    <div className={sendAnywayCss}>
      <Button
        className={wrappingButtonCss}
        variant="tertiary"
        size="medium"
        onPress={() => {
          allowPressedRef.current = true
          onAllowSendingAnyway()
        }}
      >
        {t("allow-sending-unfinished")}
      </Button>
      <p className={stateHintCss}>{t("allow-sending-unfinished-hint")}</p>
    </div>
  )

  const helpLink = pasteHelp !== null && <PasteHelp {...pasteHelp} />
  /** Where no new link is offered, one the student made stays removable. */
  const existingLinkHelp = pasteHelp?.pasteLink.link && (
    <PasteHelp {...pasteHelp} canCreate={false} />
  )

  if (report.results === null) {
    const { problem } = report
    if (isOutdated) {
      return (
        <>
          {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
          <Infobox tone="info">{t("tests-outdated")}</Infobox>
          <Disclosure
            className={resultsDisclosureCss}
            variant="plain"
            title={t("previous-test-results")}
          >
            <p>{t(testProblemMessageKey(problem))}</p>
          </Disclosure>
          {existingLinkHelp}
        </>
      )
    }
    if (problem.kind === "timed-out") {
      if (sendGate === "open") {
        return (
          <>
            {sendingAllowed(t("tests-timed-out"))}
            {helpLink}
          </>
        )
      }
      return (
        <>
          {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
          <Infobox tone="warning">{t("tests-timed-out")}</Infobox>
          {helpLink}
          {sendGate === "timed-out" && sendAnyway}
        </>
      )
    }
    if (problem.kind === "could-not-run") {
      return (
        <>
          {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
          <Infobox tone="warning">
            <p className={infoboxParagraphCss}>{t("tests-could-not-run")}</p>
            <p className={infoboxParagraphCss}>{t("tests-could-not-run-send-anyway")}</p>
            <Disclosure variant="plain" title={t("technical-details")}>
              <pre className={monospaceBlockCss}>{problem.detail}</pre>
            </Disclosure>
          </Infobox>
          {helpLink}
        </>
      )
    }
    // oxlint-disable-next-line i18next/no-literal-string -- tone name
    return <Infobox tone="neutral">{t("tests-unavailable")}</Infobox>
  }

  const results = report.results.testResults
  const { passed, total, allPassed } = summarizeTestResults(results)

  if (isOutdated) {
    return (
      <>
        {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
        <Infobox tone="info">{t("tests-outdated")}</Infobox>
        <Disclosure
          className={resultsDisclosureCss}
          variant="plain"
          title={t("previous-test-results")}
          defaultExpanded
        >
          <TestResultList results={results} />
        </Disclosure>
        {existingLinkHelp}
      </>
    )
  }

  if (allPassed) {
    return (
      <>
        {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
        <Infobox tone="success">
          {isSubmitAvailable ? t("tests-all-passed") : t("tests-all-passed-short")}
        </Infobox>
        {/* Foldable, so the student can bring Submit closer on a phone. */}
        <Disclosure
          className={resultsDisclosureCss}
          variant="plain"
          title={t("tests-count", { total })}
          defaultExpanded
        >
          <TestResultList results={results} />
        </Disclosure>
        {existingLinkHelp}
      </>
    )
  }

  return (
    <>
      {sendGate === "open" ? (
        sendingAllowed(t("tests-passed-count", { passed, total }))
      ) : (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox className={summaryCss} tone="warning">
          {t("tests-some-failed", { passed, total })}
        </Infobox>
      )}
      <TestResultList results={results} />
      {helpLink}
      {sendGate === "tests-failed" && sendAnyway}
    </>
  )
}
