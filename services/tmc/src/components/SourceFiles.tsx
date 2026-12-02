import "highlight.js/styles/github.css"
import { css } from "@emotion/css"
import hljs from "highlight.js/lib/core"
import c from "highlight.js/lib/languages/c"
import cpp from "highlight.js/lib/languages/cpp"
import csharp from "highlight.js/lib/languages/csharp"
import java from "highlight.js/lib/languages/java"
import javascript from "highlight.js/lib/languages/javascript"
import python from "highlight.js/lib/languages/python"
import r from "highlight.js/lib/languages/r"
import typescript from "highlight.js/lib/languages/typescript"
import { useMemo } from "react"

import type { ExerciseFile, PublicSpec } from "@/util/stateInterfaces"
import { studentFilesInEditorOrder } from "@/util/studentFiles"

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

const figureCss = css`
  margin: 0 0 var(--space-4);
`

const captionCss = css`
  margin-bottom: var(--space-2);
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  font-weight: 600;
  color: var(--color-gray-600);
`

const preCss = css`
  margin: 0;
  padding: var(--space-3) var(--space-4);
  /* Indentation is syntax in Python, so lines never wrap; a long one scrolls sideways. */
  overflow-x: auto;
  white-space: pre;
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  line-height: 1.6;
  color: var(--color-gray-700);
  background: var(--color-clear-50);
  border: 1px solid var(--color-clear-400);
  border-radius: var(--radius-1);

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`

const CodeFile: React.FC<{ file: ExerciseFile }> = ({ file }) => {
  const language = extensionToLanguage(file.filepath)
  const highlighted = useMemo(
    () =>
      language !== undefined && hljs.getLanguage(language) !== undefined
        ? hljs.highlight(file.contents, { language, ignoreIllegals: true }).value
        : null,
    [file.contents, language],
  )
  return (
    <figure className={figureCss}>
      <figcaption className={captionCss}>{file.filepath}</figcaption>
      {/* Focusable so a keyboard user can scroll a long line into view. */}
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- scrollable region */}
      <pre className={preCss} tabIndex={0}>
        {highlighted === null ? (
          <code>{file.contents}</code>
        ) : (
          // oxlint-disable-next-line react/no-danger -- highlight.js escapes the code; the markup is its own spans
          <code dangerouslySetInnerHTML={{ __html: highlighted }} />
        )}
      </pre>
    </figure>
  )
}

/**
 * The student files among `files`, or every file when the spec names none, as read-only,
 * syntax-highlighted code sized to its content.
 */
const SourceFiles: React.FC<{ files: ExerciseFile[]; publicSpec: PublicSpec }> = ({
  files,
  publicSpec,
}) => {
  const shown =
    publicSpec.student_file_paths.length > 0 ? studentFilesInEditorOrder(files, publicSpec) : files
  return (
    <>
      {shown.map((file) => (
        <CodeFile key={file.filepath} file={file} />
      ))}
    </>
  )
}

export default SourceFiles
