import "@/util/monacoLoader"
import { css, cx } from "@emotion/css"
import { Editor, type OnMount } from "@monaco-editor/react"
import React, { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { Spinner } from "@/shared-module/components/components/Spinner"

import { hintCss, regionCss } from "../styles"
import { extensionToLanguage } from "../utils"

/** The editor grows with its content between these heights, then scrolls. */
const MIN_HEIGHT_PX = 160
const MAX_HEIGHT_PX = 600
const LINE_HEIGHT_PX = 20
const VERTICAL_PADDING_PX = 12

const clampHeight = (heightPx: number) => Math.min(MAX_HEIGHT_PX, Math.max(MIN_HEIGHT_PX, heightPx))

/** Monaco at 14 px: a monospace character's advance, and the line numbers and margin before the text. */
const CHAR_WIDTH_PX = 8.4
const GUTTER_WIDTH_PX = 50

/**
 * The content height before Monaco has measured it, so the editor does not jump once it loads.
 * `widthPx` is the editor's width; without it, long lines are counted as not wrapping.
 */
const estimateHeight = (contents: string, widthPx?: number) => {
  const charsPerRow =
    widthPx === undefined
      ? Infinity
      : Math.max(1, Math.floor((widthPx - GUTTER_WIDTH_PX) / CHAR_WIDTH_PX))
  const rows = contents
    .split("\n")
    .reduce((total, line) => total + Math.max(1, Math.ceil(line.length / charsPerRow)), 0)
  return clampHeight(rows * LINE_HEIGHT_PX + 2 * VERTICAL_PADDING_PX)
}

const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform)

/** The Tab hint only helps with a keyboard, which a touch device usually lacks. */
const tabHintCss = css`
  @media (hover: none) and (pointer: coarse) {
    display: none;
  }
`

interface EditorSectionProps {
  filepath: string
  contents: string
  onContentsChange: (contents: string) => void
  /** Called once the editor has loaded and can be typed in. */
  onReady: () => void
  /** Changes when the editor should take focus. */
  focusRequest: number
}

export const EditorSection: React.FC<EditorSectionProps> = ({
  filepath,
  contents,
  onContentsChange,
  onReady,
  focusRequest,
}) => {
  const { t } = useTranslation()
  const hintId = useId()
  const [heightPx, setHeightPx] = useState(() => estimateHeight(contents))
  const language = extensionToLanguage(filepath)
  const ariaLabel = t("code-editor-label", { file: filepath })

  const options = useMemo(
    () => ({
      ariaLabel,
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      // oxlint-disable-next-line i18next/no-literal-string -- Monaco option value
      wordWrap: "on" as const,
      overviewRulerLanes: 0,
      overviewRulerBorder: false,
      hideCursorInOverviewRuler: true,
      padding: { top: VERTICAL_PADDING_PX, bottom: VERTICAL_PADDING_PX },
      lineNumbersMinChars: 3,
      folding: false,
      fontSize: 14,
      lineHeight: LINE_HEIGHT_PX,
      automaticLayout: true,
      scrollbar: {
        // A long course page must keep scrolling when the pointer passes over the editor.
        alwaysConsumeMouseWheel: false,
        verticalScrollbarSize: 10,
        horizontalScrollbarSize: 10,
      },
    }),
    [ariaLabel],
  )

  const editorRef = useRef<Parameters<OnMount>[0] | null>(null)
  const contentsRef = useRef(contents)
  contentsRef.current = contents

  const regionRef = useRef<HTMLDivElement>(null)
  // Before Monaco loads, re-estimate with the real width so wrapped lines are counted too.
  useLayoutEffect(() => {
    const widthPx = regionRef.current?.clientWidth
    if (widthPx && !editorRef.current) {
      setHeightPx(estimateHeight(contentsRef.current, widthPx))
    }
  }, [])

  // The editor is uncontrolled: the wrapper's `value` sync pushes no undo stop before its edit, so
  // Ctrl+Z after a reset would also drop the student's last typing.
  useEffect(() => {
    const editor = editorRef.current
    if (editor) {
      replaceContents(editor, contents)
    }
  }, [contents])

  useEffect(() => {
    if (focusRequest !== 0) {
      editorRef.current?.focus()
    }
  }, [focusRequest])

  const onMount: OnMount = (editor) => {
    editorRef.current = editor
    replaceContents(editor, contentsRef.current)
    const fitToContent = () => setHeightPx(clampHeight(editor.getContentHeight()))
    editor.onDidContentSizeChange(fitToContent)
    fitToContent()
    // Monaco has no option for a description; its input element is the textarea or, where the
    // browser supports EditContext, a div with the textbox role.
    const input = editor.getDomNode()?.querySelector("textarea, [role='textbox']")
    // oxlint-disable-next-line i18next/no-literal-string -- attribute name
    input?.setAttribute("aria-describedby", hintId)
    onReady()
  }

  return (
    <div>
      <div
        ref={regionRef}
        className={cx(
          regionCss,
          css`
            height: ${heightPx}px;
          `,
        )}
      >
        <Editor
          height="100%"
          width="100%"
          {...omitUndefined({ language })}
          defaultValue={contents}
          onChange={(value) => {
            if (value !== undefined) {
              onContentsChange(value)
            }
          }}
          onMount={onMount}
          loading={<Spinner />}
          options={options}
        />
      </div>
      <p id={hintId} className={cx(hintCss, tabHintCss)}>
        {isMac ? t("editor-tab-hint-mac") : t("editor-tab-hint")}
      </p>
    </div>
  )
}

function replaceContents(editor: Parameters<OnMount>[0], contents: string) {
  const model = editor.getModel()
  if (!model || model.getValue() === contents) {
    return
  }
  editor.pushUndoStop()
  editor.executeEdits(null, [{ range: model.getFullModelRange(), text: contents }])
  editor.pushUndoStop()
}
