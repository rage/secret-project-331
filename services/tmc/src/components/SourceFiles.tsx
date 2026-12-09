import "highlight.js/styles/github.css"
import { css, cx } from "@emotion/css"
import { File } from "@vectopus/atlas-icons-react"
import hljs from "highlight.js/lib/core"
import c from "highlight.js/lib/languages/c"
import cpp from "highlight.js/lib/languages/cpp"
import csharp from "highlight.js/lib/languages/csharp"
import java from "highlight.js/lib/languages/java"
import javascript from "highlight.js/lib/languages/javascript"
import python from "highlight.js/lib/languages/python"
import r from "highlight.js/lib/languages/r"
import typescript from "highlight.js/lib/languages/typescript"
import React, { useId, useMemo, useState } from "react"

import { ChevronIcon } from "@/shared-module/components/components/primitives/ChevronIcon"
import { indentationColumns, splitHighlightedLines } from "@/util/highlightedLines"
import type { ExerciseFile, PublicSpec } from "@/util/stateInterfaces"
import { filesShownFor } from "@/util/studentFiles"

import { extensionToLanguage } from "./AnswerBrowserExercise/utils/extensionToLanguage"

// Only the languages TMC exercises are written in, to keep highlight.js's bundle small.
for (const [name, language] of Object.entries({
  c,
  cpp,
  csharp,
  java,
  javascript,
  python,
  r,
  typescript,
})) {
  hljs.registerLanguage(name, language)
}

/** A wrapped line continues this many columns past its own indentation, so it never reads as a dedent. */
const HANGING_INDENT_COLUMNS = 4

/** Keeps an empty line one line tall. */
const EMPTY_LINE = "\u200B"

const listCss = css`
  margin: 0 0 var(--space-4);
  padding: 0;
  list-style: none;
  border: 1px solid var(--color-clear-400);
  border-radius: var(--radius-2);
  overflow: hidden;
`

const itemCss = css`
  & + & {
    border-top: 1px solid var(--color-clear-400);
  }
`

const rowCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  min-height: var(--control-height-md);
  padding: var(--space-2) var(--space-3-5);
  border: 0;
  background: var(--color-clear-100);
  color: var(--color-gray-700);
  font: inherit;
  font-size: var(--font-size-1);
  text-align: start;
  cursor: pointer;

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: calc(var(--focus-ring-width) * -1);
  }
`

const chevronCss = css`
  display: inline-flex;
  flex: none;
  color: var(--color-gray-600);
  transition: transform 0.2s ease;

  &[data-expanded="true"] {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

const fileIconCss = css`
  display: inline-flex;
  flex: none;
  color: var(--color-gray-500);
`

const pathCss = css`
  min-width: 0;
  overflow-wrap: anywhere;
`

const folderCss = css`
  color: var(--color-gray-500);
`

const fileNameCss = css`
  font-weight: 600;
`

const preCss = css`
  margin: 0;
  padding: var(--space-3) var(--space-4) var(--space-3) 0;
  tab-size: 4;
  border-top: 1px solid var(--color-clear-400);
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  line-height: 1.6;
  color: var(--color-gray-700);
  background: var(--color-clear-50);
`

const lineCss = css`
  display: grid;
  grid-template-columns: 2.5rem minmax(0, 1fr);
`

const citedLineCss = css`
  background: var(--color-yellow-100);
`

const lineNumberCss = css`
  padding-right: var(--space-3);
  text-align: right;
  color: var(--color-gray-400);
  user-select: none;
`

/** Wrapped rows start `--hang` columns in, under the line's own text. */
const lineTextCss = css`
  min-width: 0;
  padding-left: calc(var(--hang) * 1ch);
  text-indent: calc(var(--hang) * -1ch);
  white-space: pre-wrap;
  overflow-wrap: break-word;
`

/** The path in the UI font, its folder muted so the file name stands out. */
const FilePath: React.FC<{ path: string }> = ({ path }) => {
  const slash = path.lastIndexOf("/")
  return (
    <span className={pathCss}>
      {slash !== -1 && <span className={folderCss}>{path.slice(0, slash + 1)}</span>}
      <span className={fileNameCss}>{path.slice(slash + 1)}</span>
    </span>
  )
}

interface CodeLine {
  text: string
  /** highlight.js markup of the line, or undefined when its language is not highlighted. */
  highlighted: string | undefined
  hangColumns: number
}

function codeLinesOf(filepath: string, contents: string): CodeLine[] {
  const language = extensionToLanguage(filepath)
  const highlightedLines =
    language !== undefined && hljs.getLanguage(language) !== undefined
      ? splitHighlightedLines(hljs.highlight(contents, { language, ignoreIllegals: true }).value)
      : null
  return contents.split("\n").map((text, index) => ({
    text,
    highlighted: highlightedLines?.[index],
    hangColumns: indentationColumns(text) + HANGING_INDENT_COLUMNS,
  }))
}

const LineText: React.FC<{ line: CodeLine }> = ({ line }) => {
  const style = { "--hang": line.hangColumns } as React.CSSProperties
  if (line.highlighted === undefined) {
    return (
      // oxlint-disable-next-line react/forbid-dom-props -- per-line value for the static class
      <span className={lineTextCss} style={style}>
        {line.text || EMPTY_LINE}
      </span>
    )
  }
  return (
    <span
      className={lineTextCss}
      // oxlint-disable-next-line react/forbid-dom-props -- per-line value for the static class
      style={style}
      // oxlint-disable-next-line react/no-danger -- highlight.js escapes the code; the markup is its own spans
      dangerouslySetInnerHTML={{ __html: line.highlighted || EMPTY_LINE }}
    />
  )
}

/**
 * Numbered, highlighted code that wraps instead of scrolling sideways; `citedLines` (1-based) are
 * marked, for feedback that names a line.
 */
const CodeLines: React.FC<{ file: ExerciseFile; citedLines: ReadonlySet<number> }> = ({
  file,
  citedLines,
}) => {
  const lines = useMemo(
    () => codeLinesOf(file.filepath, file.contents),
    [file.filepath, file.contents],
  )
  return (
    <pre className={preCss}>
      <code>
        {lines.map((line, index) => (
          <span key={index} className={cx(lineCss, citedLines.has(index + 1) && citedLineCss)}>
            <span className={lineNumberCss} aria-hidden="true">
              {index + 1}
            </span>
            <LineText line={line} />
          </span>
        ))}
      </code>
    </pre>
  )
}

const FileItem = React.memo<{ file: ExerciseFile; citedLines: ReadonlySet<number> }>(
  function FileItem({ file, citedLines }) {
    const [expanded, setExpanded] = useState(true)
    const panelId = useId()
    return (
      <li className={itemCss}>
        <button
          type="button"
          className={rowCss}
          aria-expanded={expanded}
          aria-controls={panelId}
          onClick={() => setExpanded((open) => !open)}
        >
          <span className={chevronCss} data-expanded={expanded}>
            {/* oxlint-disable-next-line i18next/no-literal-string -- icon direction */}
            <ChevronIcon direction="right" />
          </span>
          <span className={fileIconCss} aria-hidden="true">
            <File size={16} />
          </span>
          <FilePath path={file.filepath} />
        </button>
        <div id={panelId} hidden={!expanded}>
          {expanded && <CodeLines file={file} citedLines={citedLines} />}
        </div>
      </li>
    )
  },
)

const NO_CITED_LINES: ReadonlySet<number> = new Set()

interface Props {
  files: ExerciseFile[]
  publicSpec: PublicSpec
  /** Names the list for screen readers. */
  label: string
  /** Lines to mark per file path, 1-based. */
  citedLines?: ReadonlyMap<string, ReadonlySet<number>>
}

/**
 * The files {@link filesShownFor} picks, as a list of files with each one's code open under its
 * row.
 */
const SourceFiles: React.FC<Props> = ({ files, publicSpec, label, citedLines }) => {
  const shown = filesShownFor(files, publicSpec)
  if (shown.length === 0) {
    return null
  }
  return (
    <ul className={listCss} aria-label={label}>
      {shown.map((file) => (
        <FileItem
          key={file.filepath}
          file={file}
          citedLines={citedLines?.get(file.filepath) ?? NO_CITED_LINES}
        />
      ))}
    </ul>
  )
}

export default SourceFiles
