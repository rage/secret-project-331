import "@/util/monacoLoader"
import { css, cx } from "@emotion/css"
import { Editor, type OnMount } from "@monaco-editor/react"
import React, { useEffect, useId, useMemo, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { omitUndefined } from "@/shared-module/common/utils/nullability"

import { hintCss, regionCss } from "../styles"
import { extensionToLanguage } from "../utils"

/** The editor grows with its content between these heights, then scrolls. */
const MIN_HEIGHT_PX = 160
const MAX_HEIGHT_PX = 600

const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform)

interface EditorSectionProps {
  filepath: string
  contents: string
  onContentsChange: (contents: string) => void
}

export const EditorSection: React.FC<EditorSectionProps> = ({
  filepath,
  contents,
  onContentsChange,
}) => {
  const { t } = useTranslation()
  const hintId = useId()
  const [heightPx, setHeightPx] = useState(MIN_HEIGHT_PX)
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
      padding: { top: 12, bottom: 12 },
      lineNumbersMinChars: 3,
      folding: false,
      fontSize: 14,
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

  // The editor is uncontrolled: the wrapper's `value` sync pushes no undo stop before its edit, so
  // Ctrl+Z after a reset would also drop the student's last typing.
  useEffect(() => {
    const editor = editorRef.current
    if (editor) {
      replaceContents(editor, contents)
    }
  }, [contents])

  const onMount: OnMount = (editor) => {
    editorRef.current = editor
    replaceContents(editor, contentsRef.current)
    const fitToContent = () =>
      setHeightPx(Math.min(MAX_HEIGHT_PX, Math.max(MIN_HEIGHT_PX, editor.getContentHeight())))
    editor.onDidContentSizeChange(fitToContent)
    fitToContent()
    // Monaco has no option for a description; its input element is the textarea or, where the
    // browser supports EditContext, a div with the textbox role.
    const input = editor.getDomNode()?.querySelector("textarea, [role='textbox']")
    // oxlint-disable-next-line i18next/no-literal-string -- attribute name
    input?.setAttribute("aria-describedby", hintId)
  }

  return (
    <div>
      <div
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
          options={options}
        />
      </div>
      <p id={hintId} className={hintCss}>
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
