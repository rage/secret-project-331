import { css, cx } from "@emotion/css"
import React, { useEffect, useId, useRef, useState } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"

import type { OutputSegment, RunError } from "../hooks/useRunOutput"
import { infoboxParagraphCss, monospaceBlockCss, stateHintCss } from "../styles"

const transcriptLineCss = css`
  margin: 0;
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
  white-space: pre-wrap;
  overflow-wrap: break-word;
`

const submittedLineCss = css`
  padding: 1px var(--space-2);
  border-radius: var(--radius-1);
  background: var(--color-clear-200);
`

const inputLabelCss = css`
  display: block;
  margin: var(--space-3) 0 var(--space-2);
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
`

const inputRowCss = css`
  display: flex;
  gap: var(--space-3);
  max-width: 400px;
`

const inputCss = css`
  box-sizing: border-box;
  flex: 1 1 auto;
  min-width: 0;
  height: var(--control-height-md);
  padding: 0 var(--space-3);
  border: 1px solid var(--field-border);
  border-radius: var(--radius-1);
  font-family: var(--font-mono);
  font-size: var(--font-size-1);

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`

const errorCss = css`
  margin-top: var(--space-3);
  padding: var(--space-3) var(--space-4);
  border-left: 4px solid var(--color-red-500);
  background: var(--color-red-50);

  p {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-1);
    color: var(--color-gray-700);
  }
`

const noticeCss = css`
  margin-top: var(--space-3);
`

const noOutputCss = cx(
  stateHintCss,
  css`
    margin: 0;
  `,
)

/** Errors Python raises before running any of the program. */
const SYNTAX_ERROR_TYPES = new Set(["SyntaxError", "IndentationError", "TabError"])

/** Whether `error` kept the program from starting at all, rather than stopping it midway. */
export function isStartError(error: RunError): boolean {
  return error.kind === "python" && SYNTAX_ERROR_TYPES.has(error.type)
}

/** Merges consecutive stdout segments so they render as one block. */
function mergeStdoutSegments(segments: OutputSegment[]): OutputSegment[] {
  const merged: OutputSegment[] = []
  for (const segment of segments) {
    const last = merged.at(-1)
    if (segment.type === "stdout" && last?.type === "stdout") {
      merged[merged.length - 1] = { type: "stdout", text: last.text + segment.text }
    } else {
      merged.push(segment)
    }
  }
  return merged
}

const PythonErrorLead: React.FC<{ error: Extract<RunError, { kind: "python" }> }> = ({ error }) => {
  const { t } = useTranslation()
  if (isStartError(error)) {
    return error.line === null
      ? t("run-syntax-error")
      : t("run-syntax-error-on-line", { line: error.line })
  }
  return error.line === null ? t("run-error") : t("run-error-on-line", { line: error.line })
}

const RunErrorNotice: React.FC<{ error: RunError }> = ({ error }) => {
  const { t } = useTranslation()
  if (error.kind === "python") {
    return (
      <div className={errorCss} role="alert">
        <p>
          <PythonErrorLead error={error} />
        </p>
        {/* Python's own wording stays as is: it is what students will search for. */}
        <pre className={monospaceBlockCss}>{`${error.type}: ${error.message}`}</pre>
      </div>
    )
  }
  // Not the student's fault, so not the red box of an error in their program.
  if (error.kind === "input-unsupported") {
    return (
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      <Infobox className={noticeCss} tone="warning" announce>
        <p className={infoboxParagraphCss}>{t("input-unsupported-reason")}</p>
        <p className={infoboxParagraphCss}>{t("input-unsupported-advice")}</p>
      </Infobox>
    )
  }
  return (
    // oxlint-disable-next-line i18next/no-literal-string -- tone name
    <Infobox className={noticeCss} tone="warning" announce>
      <p className={infoboxParagraphCss}>{t("run-could-not-start")}</p>
      <Disclosure variant="plain" title={t("technical-details")}>
        <pre className={monospaceBlockCss}>{error.detail}</pre>
      </Disclosure>
    </Infobox>
  )
}

interface StdinFieldProps {
  waitingForInput: boolean
  stdinPrompt: string
  submitStdinLine: (line: string) => void
}

/** The input() field of one Run; it unmounts when the Run ends, which clears unsent text. */
const StdinField: React.FC<StdinFieldProps> = ({
  waitingForInput,
  stdinPrompt,
  submitStdinLine,
}) => {
  const { t } = useTranslation()
  const [stdinValue, setStdinValue] = useState("")
  const inputRef = useRef<HTMLInputElement>(null)
  const inputId = useId()
  const promptId = useId()

  useEffect(() => {
    if (waitingForInput) {
      inputRef.current?.focus()
    }
  }, [waitingForInput])

  const submit = () => {
    if (waitingForInput) {
      submitStdinLine(stdinValue)
      setStdinValue("")
      // The OK button had focus; the next input() reads from the field again.
      inputRef.current?.focus()
    }
  }

  return (
    <>
      <label htmlFor={inputId} className={inputLabelCss}>
        {t("enter-input-press-enter")}
      </label>
      {/* An OK button too: a phone keyboard may hide its Enter key. */}
      <div className={inputRowCss}>
        <input
          id={inputId}
          ref={inputRef}
          className={inputCss}
          type="text"
          value={stdinValue}
          readOnly={!waitingForInput}
          aria-describedby={promptId}
          onChange={(e) => setStdinValue(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault()
              submit()
            }
          }}
        />
        <Button
          variant="secondary"
          size="medium"
          disabled={!waitingForInput}
          onPress={submit}
          data-testid="stdin-ok-btn"
        >
          {t("submit-input")}
        </Button>
      </div>
      <VisuallyHidden id={promptId}>{stdinPrompt}</VisuallyHidden>
    </>
  )
}

interface RunOutputContentProps {
  segments: OutputSegment[]
  runExecuting: boolean
  runFinished: boolean
  runError: RunError | null
  waitingForInput: boolean
  /** Prompt the waiting input() printed, e.g. "Give x: ". */
  stdinPrompt: string
  submitStdinLine: (line: string) => void
}

/** A Run's transcript: output, the lines typed for input(), the input field and any error. */
export const RunOutputContent: React.FC<RunOutputContentProps> = ({
  segments,
  runExecuting,
  runFinished,
  runError,
  waitingForInput,
  stdinPrompt,
  submitStdinLine,
}) => {
  const { t } = useTranslation()

  // Kept mounted between input() calls of one Run, so focus stays in it after Enter.
  const showInput = runExecuting && segments.some((segment) => segment.type === "input")

  return (
    <>
      {mergeStdoutSegments(segments).map((segment, index) =>
        segment.type === "stdout" ? (
          <pre key={`stdout-${index.toString()}`} className={transcriptLineCss}>
            {segment.text}
          </pre>
        ) : (
          <p key={`input-${index.toString()}`} className={transcriptLineCss}>
            {segment.prompt}
            {segment.line !== "" && <span className={submittedLineCss}>{segment.line}</span>}
          </p>
        ),
      )}
      {showInput && (
        <StdinField
          waitingForInput={waitingForInput}
          stdinPrompt={stdinPrompt}
          submitStdinLine={submitStdinLine}
        />
      )}
      {runFinished && runError === null && segments.length === 0 && (
        <p className={noOutputCss}>{t("run-no-output")}</p>
      )}
      {runError !== null && <RunErrorNotice error={runError} />}
    </>
  )
}
