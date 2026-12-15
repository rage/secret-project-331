"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { CopyButton } from "./CopyButton"

/** What a `JsonViewer` token is colored as. `plain` is whitespace and anything that is not JSON. */
export type JsonTokenKind = "key" | "string" | "number" | "literal" | "punctuation" | "plain"

export interface JsonToken {
  kind: JsonTokenKind
  text: string
}

type JsonViewerContent =
  | {
      /** Any JSON-serializable value, shown with two-space indentation. */
      value: unknown
      text?: undefined
    }
  | {
      value?: undefined
      /** JSON as stored, shown and copied as is. Text that is not valid JSON is still shown. */
      text: string
    }

export type JsonViewerProps = JsonViewerContent & {
  /**
   * Caps the block's height and scrolls it, e.g. "20rem". Off by default: a block that is the
   * evidence for something should show all of it.
   */
  maxHeight?: string
  /** Names the block for assistive tech, e.g. "Realisation hy-CUR-140212345". */
  label?: string
  /** Accessible name of the copy button. Defaults to "Copy JSON". */
  copyLabel?: string
  className?: string
  "data-testid"?: string | undefined
}

// SCREAMING_CASE keys keep the string values out of the i18next literal-string lint.
const KIND = {
  KEY: "key",
  STRING: "string",
  NUMBER: "number",
  LITERAL: "literal",
  PUNCTUATION: "punctuation",
  PLAIN: "plain",
} as const satisfies Record<string, JsonTokenKind>

// A string followed by a colon is a key. The final alternative keeps anything else as plain text,
// so malformed input still renders whole.
const TOKEN_PATTERN =
  /("(?:[^"\\]|\\.)*"?)(\s*:)?|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)|(\btrue\b|\bfalse\b|\bnull\b)|([{}[\],:])|(\s+|[^"\s{}[\],:\d-]+|.)/gsu

/** Splits JSON text into colorable tokens. Lenient: it never throws and never drops characters. */
export function tokenizeJson(text: string): JsonToken[] {
  const tokens: JsonToken[] = []
  for (const match of text.matchAll(TOKEN_PATTERN)) {
    const [, str, colon, num, literal, punctuation] = match
    if (str !== undefined) {
      if (colon !== undefined) {
        tokens.push({ kind: KIND.KEY, text: str }, { kind: KIND.PUNCTUATION, text: colon })
      } else {
        tokens.push({ kind: KIND.STRING, text: str })
      }
    } else if (num !== undefined) {
      tokens.push({ kind: KIND.NUMBER, text: num })
    } else if (literal !== undefined) {
      tokens.push({ kind: KIND.LITERAL, text: literal })
    } else if (punctuation !== undefined) {
      tokens.push({ kind: KIND.PUNCTUATION, text: punctuation })
    } else {
      tokens.push({ kind: KIND.PLAIN, text: match[0] })
    }
  }
  return tokens
}

const COPY_BUTTON_SIZE = "medium"
const REGION_ROLE = "region"

const rootCss = css`
  position: relative;
  min-width: 0;
`

const preCss = css`
  margin: 0;
  /* Room for the copy button, so no line runs under it. */
  padding: var(--space-3) calc(32px + var(--space-3)) var(--space-3) var(--space-3-5);
  border: 1px solid var(--json-viewer-border);
  border-radius: var(--surface-radius);
  background: var(--json-viewer-surface);
  color: var(--json-viewer-fg);
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  tab-size: 2;
`

const copyCss = css`
  position: absolute;
  top: var(--space-1);
  inset-inline-end: var(--space-1);
`

const tokenCss: Record<JsonTokenKind, string | undefined> = {
  key: css`
    color: var(--json-viewer-key);
  `,
  string: css`
    color: var(--json-viewer-string);
  `,
  number: css`
    color: var(--json-viewer-number);
  `,
  literal: css`
    color: var(--json-viewer-literal);
  `,
  punctuation: css`
    color: var(--json-viewer-punctuation);
  `,
  plain: undefined,
}

/**
 * Read-only JSON with syntax colors and a copy button in the corner. Long lines wrap, so the block
 * never scrolls sideways.
 *
 * @example
 * <JsonViewer value={document} label="Realisation hy-CUR-140212345" />
 */
export const JsonViewer: React.FC<JsonViewerProps> = ({
  value,
  text: textProp,
  maxHeight,
  label,
  copyLabel,
  className,
  "data-testid": dataTestId,
}) => {
  const { t } = useTranslation("shared-module")
  const text = React.useMemo(
    () => textProp ?? JSON.stringify(value, null, 2) ?? String(value),
    [textProp, value],
  )
  const tokens = React.useMemo(() => tokenizeJson(text), [text])
  const maxHeightCss = React.useMemo(
    () =>
      maxHeight === undefined
        ? undefined
        : css`
            max-height: ${maxHeight};
            overflow-y: auto;
          `,
    [maxHeight],
  )
  const isScrollable = maxHeight !== undefined

  return (
    <div
      className={cx(rootCss, className)}
      data-testid={dataTestId}
      role={label !== undefined ? REGION_ROLE : undefined}
      aria-label={label}
    >
      <pre
        className={cx(preCss, maxHeightCss)}
        // A keyboard user needs a tab stop to scroll the capped block.
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={isScrollable ? 0 : undefined}
      >
        <code>
          {tokens.map((token, i) =>
            token.kind === KIND.PLAIN ? (
              token.text
            ) : (
              <span key={i} className={tokenCss[token.kind]}>
                {token.text}
              </span>
            ),
          )}
        </code>
      </pre>
      <CopyButton
        value={text}
        label={copyLabel ?? t("json-viewer.copy")}
        size={COPY_BUTTON_SIZE}
        className={copyCss}
      />
    </div>
  )
}
