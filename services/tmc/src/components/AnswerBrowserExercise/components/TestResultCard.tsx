import { css, cx } from "@emotion/css"
import { CheckCircle, XmarkCircle } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { Disclosure } from "@/shared-module/components/components/Disclosure"
import type { TestResult } from "@/tmc/cli"

import { monospaceBlockCss } from "../styles"

const cardCss = css`
  padding: var(--space-3) var(--space-4);
  border-left: 4px solid;
  background: var(--color-clear-50);

  & + & {
    margin-top: var(--space-3);
  }
`

const headerCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  column-gap: var(--space-3);
  margin-bottom: var(--space-2);
  font-size: var(--font-size-1);
`

const statusCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  font-weight: 600;
`

const nameCss = css`
  font-family: var(--font-mono);
  color: var(--color-gray-600);
  overflow-wrap: anywhere;
`

const tracebackCss = css`
  margin-top: var(--space-2);
`

/**
 * Drops frames that say nothing about the student's program: unittest's own code, and in the
 * browser the generated test script (`<exec>`) and TMC's helpers (`<string>`).
 */
export function studentTracebackFrames(frames: string[] | undefined): string[] {
  return (frames ?? []).filter(
    (frame) =>
      !frame.includes("/unittest/") &&
      !frame.includes('File "<exec>"') &&
      !frame.includes('File "<string>"'),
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
export const TestResultCard: React.FC<TestResultCardProps> = (p) => {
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
      <div className={headerCss}>
        <span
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
        </span>
        <span className={nameCss}>{p.name}</span>
      </div>
      {p.message && <pre className={monospaceBlockCss}>{p.message}</pre>}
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
