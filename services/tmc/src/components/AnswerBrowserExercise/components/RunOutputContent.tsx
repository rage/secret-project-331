import { css } from "@emotion/css"
import React, { useEffect, useId, useRef, useState } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { Disclosure } from "@/shared-module/components/components/Disclosure"

import type { OutputSegment, RunError } from "../hooks/useRunOutput"
import { hintCss, monospaceBlockCss } from "../styles"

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

const inputCss = css`
  box-sizing: border-box;
  width: 100%;
  max-width: 400px;
  padding: var(--space-2) var(--space-3);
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

const RunErrorNotice: React.FC<{ error: RunError }> = ({ error }) => {
  const { t } = useTranslation()
  return (
    <div className={errorCss} role="alert">
      {error.kind === "python" && (
        <>
          <p>
            {error.line === null ? t("run-error") : t("run-error-on-line", { line: error.line })}
          </p>
          {/* Python's own wording stays as is: it is what students will search for. */}
          <pre className={monospaceBlockCss}>{`${error.type}: ${error.message}`}</pre>
        </>
      )}
      {error.kind === "input-unsupported" && <p>{t("input-needs-service-worker")}</p>}
      {error.kind === "internal" && (
        <>
          <p>{t("run-could-not-start")}</p>
          <Disclosure variant="plain" title={t("technical-details")}>
            <pre className={monospaceBlockCss}>{error.detail}</pre>
          </Disclosure>
        </>
      )}
    </div>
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

  return (
    <>
      <label htmlFor={inputId} className={inputLabelCss}>
        {t("enter-input-press-enter")}
      </label>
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
          if (e.key === "Enter" && waitingForInput) {
            e.preventDefault()
            submitStdinLine(stdinValue)
            setStdinValue("")
          }
        }}
      />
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
        <p className={hintCss}>{t("run-no-output")}</p>
      )}
      {runError !== null && <RunErrorNotice error={runError} />}
    </>
  )
}
