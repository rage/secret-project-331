import { css, cx } from "@emotion/css"
import { CheckCircle, XmarkCircle } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { Disclosure } from "@/shared-module/components/components/Disclosure"
import type { TestResult } from "@/tmc/cli"
import { readableTestName } from "@/util/testNames"

import { monospaceBlockCss } from "../styles"

const cardCss = css`
  padding: var(--space-3) var(--space-4);
  border-left: 4px solid;
  background: var(--color-clear-50);

  & + & {
    margin-top: var(--space-3);
  }
`

const statusCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-2);
  margin: 0 0 var(--space-1);
  font-size: var(--font-size-1);
  font-weight: 600;
`

const nameCss = css`
  margin: 0 0 var(--space-1);
  font-size: var(--font-size-1);
  font-weight: 600;
  color: var(--color-gray-700);
  overflow-wrap: anywhere;
`

const messageCss = css`
  margin: 0;
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
  white-space: pre-wrap;
  overflow-wrap: break-word;
`

const outputCss = css`
  margin-top: var(--space-1);
`

const tracebackCss = css`
  margin-top: var(--space-1);
`

/**
 * Frames from unittest's own code say nothing about the student's program. The browser's test
 * script reports only the student's frames already.
 */
function studentTracebackFrames(frames: string[] | undefined): string[] {
  return (frames ?? []).filter((frame) => !frame.includes("/unittest/"))
}

/**
 * A test's message is a sentence for the student, but the lines after a first line that ends in a
 * colon are usually the program's output, whose spacing matters.
 */
const TestMessage: React.FC<{ message: string }> = ({ message }) => {
  const newline = message.indexOf("\n")
  const lead = newline === -1 ? message : message.slice(0, newline)
  const output = newline === -1 ? "" : message.slice(newline + 1)
  if (!lead.trimEnd().endsWith(":") || output === "") {
    return <p className={messageCss}>{message}</p>
  }
  return (
    <>
      <p className={messageCss}>{lead}</p>
      <pre className={cx(monospaceBlockCss, outputCss)}>{output}</pre>
    </>
  )
}

interface TestResultCardProps {
  name: string
  passed: boolean
  message?: string
  /** `traceback.format_tb` output, one frame per entry. */
  exception?: string[]
}

/** One test's result, as a list item of {@link TestResultList}. */
const TestResultCard: React.FC<TestResultCardProps> = (p) => {
  const { t } = useTranslation()
  const frames = studentTracebackFrames(p.exception)
  return (
    <li
      className={cx(
        cardCss,
        css`
          border-left-color: ${p.passed ? "var(--color-green-500)" : "var(--color-red-500)"};
        `,
      )}
      data-testid="test-result"
    >
      <p
        className={cx(
          statusCss,
          css`
            color: ${p.passed ? "var(--color-green-700)" : "var(--color-red-700)"};
          `,
        )}
      >
        <span aria-hidden="true">
          {p.passed ? <CheckCircle size={16} /> : <XmarkCircle size={16} />}
        </span>
        {p.passed ? t("test-result-passed") : t("test-result-failed")}
      </p>
      <p className={nameCss}>{readableTestName(p.name)}</p>
      {p.message && <TestMessage message={p.message} />}
      {frames.length > 0 && (
        <Disclosure className={tracebackCss} variant="plain" title={t("show-traceback")}>
          <pre className={monospaceBlockCss}>{frames.join("")}</pre>
        </Disclosure>
      )}
    </li>
  )
}

const listCss = css`
  margin: 0;
  padding: 0;
  list-style: none;
`

/** Test results as a list, in the order the tests ran. */
export const TestResultList: React.FC<{ results: TestResult[] }> = ({ results }) => (
  <ul className={listCss}>
    {results.map((result, index) => (
      <TestResultCard
        key={`${result.name}-${index.toString()}`}
        name={result.name}
        passed={result.successful}
        message={result.message}
        exception={result.exception}
      />
    ))}
  </ul>
)
