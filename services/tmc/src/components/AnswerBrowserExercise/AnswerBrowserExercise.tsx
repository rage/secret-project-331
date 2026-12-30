import { css } from "@emotion/css"
import React, { useEffect, useRef, useState } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { Infobox } from "@/shared-module/components/components/Infobox"
import { hasRunnableBrowserTest } from "@/util/sendGate"
import type { AnswerActivity } from "@/util/stateInterfaces"

import {
  ActionButtons,
  EditorSection,
  OutputPanel,
  RunOutputContent,
  TestResultsContent,
} from "./components"
import { isStartError } from "./components/RunOutputContent"
import { useEditorState, usePythonWorker, useRunOutput, useTestRun } from "./hooks"
import { summarizeTestResults, testProblemMessageKey } from "./hooks/useTestRun"
import { infoboxParagraphCss } from "./styles"
import type { AnswerBrowserExerciseProps } from "./types"

type OutputKind = "run" | "test"

const LIVE_REGION_ELEMENT = "div"

const TESTING: AnswerActivity = "testing"
const RUNNING: AnswerActivity = "running"
const EDITOR_LOADING: AnswerActivity = "editor-loading"

const notPythonNoteCss = css`
  margin-top: var(--space-4);
`

const AnswerBrowserExercise: React.FC<React.PropsWithChildren<AnswerBrowserExerciseProps>> = ({
  publicSpec,
  initialState,
  startingFiles,
  onFilesChange,
  sendGate,
  isSubmitAvailable,
  onTestRunFinished,
  onAllowSendingAnyway,
  onActivityChange,
  focusTestButtonRequest,
  pasteHelp,
  openParentDialog,
}) => {
  const { t } = useTranslation()
  const [editorReady, setEditorReady] = useState(false)
  const [editorFocusRequest, setEditorFocusRequest] = useState(0)
  const testButtonRef = useRef<HTMLButtonElement>(null)

  const { editorFiles, setEditorState, resetToStart, isAtStart } = useEditorState(
    initialState,
    startingFiles,
    onFilesChange,
  )
  const pythonWorker = usePythonWorker()
  const run = useRunOutput(pythonWorker)
  const test = useTestRun(publicSpec, pythonWorker)
  const [lastOutputKind, setLastOutputKind] = useState<OutputKind | null>(null)

  useEffect(() => {
    if (focusTestButtonRequest === 0) {
      return
    }
    // oxlint-disable-next-line i18next/no-literal-string -- scrollIntoView option
    testButtonRef.current?.scrollIntoView({ block: "center" })
    testButtonRef.current?.focus({ preventScroll: true })
  }, [focusTestButtonRequest])

  const isRunning = run.pyodideLoading || run.runExecuting
  const activity: AnswerActivity | null = test.testInProgress
    ? TESTING
    : isRunning
      ? RUNNING
      : editorReady
        ? null
        : EDITOR_LOADING
  // The parent's callback is a new function on every render; only a changed activity is news.
  const onActivityChangeRef = useRef(onActivityChange)
  onActivityChangeRef.current = onActivityChange
  useEffect(() => {
    onActivityChangeRef.current(activity)
  }, [activity])

  const firstFile = editorFiles[0]
  if (firstFile === undefined) {
    return (
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      <Infobox tone="warning" announce>
        <p className={infoboxParagraphCss}>{t("no-exercise-files")}</p>
        <p className={infoboxParagraphCss}>{t("no-exercise-files-advice")}</p>
      </Infobox>
    )
  }

  const { filepath, contents } = firstFile
  const isPython = filepath.endsWith(".py")
  const canTest = hasRunnableBrowserTest(publicSpec, filepath)
  const testReport = test.report
  const testIsOutdated = testReport !== null && testReport.contents !== contents

  const showTestOutput = lastOutputKind === "test" && (test.testInProgress || testReport !== null)
  const showRunOutput =
    lastOutputKind === "run" &&
    (isRunning || run.runFinished || run.segments.length > 0 || run.runError !== null)

  const runTitle = (() => {
    if (run.waitingForInput) {
      return t("waiting-for-input")
    }
    if (run.pyodideLoading) {
      return t("loading-pyodide")
    }
    if (run.runExecuting) {
      return t("running")
    }
    const error = run.runError
    if (error?.kind === "internal") {
      return t("run-could-not-run")
    }
    if (error?.kind === "input-unsupported") {
      return t("run-stopped")
    }
    return error !== null && isStartError(error) ? t("run-did-not-start") : t("output")
  })()

  // Read out by screen readers when it changes; errors announce themselves as alerts.
  const announcement = (() => {
    if (lastOutputKind === "test") {
      if (test.testInProgress) {
        return t("running-tests")
      }
      if (testReport?.results) {
        const { passed, total, allPassed } = summarizeTestResults(testReport.results.testResults)
        return allPassed ? t("tests-all-passed-short") : t("tests-some-failed", { passed, total })
      }
      if (testReport?.problem) {
        return t(testProblemMessageKey(testReport.problem))
      }
      return ""
    }
    if (lastOutputKind === "run") {
      if (run.waitingForInput) {
        return `${t("waiting-for-input")}. ${run.stdinPrompt}`
      }
      if (run.runExecuting) {
        return t("running")
      }
      if (run.runFinished && run.runError === null) {
        return t("run-finished")
      }
    }
    return ""
  })()

  const confirmReset = async () => {
    const confirmed = await openParentDialog({
      // oxlint-disable-next-line i18next/no-literal-string -- dialog type
      dialogType: "confirm",
      title: t("reset-confirm-title"),
      body: [t("reset-confirm-message")],
      confirmButtonLabel: t("reset-confirm-button"),
      cancelButtonLabel: t("button-cancel", { ns: "shared-module" }),
    })
    if (confirmed) {
      resetToStart()
      run.clearOutput()
      test.clearReport()
      setLastOutputKind(null)
      // Reset is disabled once the code is back at the start, so focus cannot return there.
      setEditorFocusRequest((request) => request + 1)
    }
  }

  return (
    <div>
      <EditorSection
        filepath={filepath}
        contents={contents}
        onContentsChange={(newContents) =>
          setEditorState(
            editorFiles.map((file) =>
              file.filepath === filepath ? { ...file, contents: newContents } : file,
            ),
          )
        }
        onReady={() => setEditorReady(true)}
        focusRequest={editorFocusRequest}
      />
      {isPython ? (
        <ActionButtons
          isRunning={isRunning}
          isEditorLoading={!editorReady}
          canTest={canTest}
          testInProgress={test.testInProgress}
          testButtonRef={testButtonRef}
          onRun={() => {
            // oxlint-disable-next-line i18next/no-literal-string -- internal state value
            setLastOutputKind("run")
            void run.runPython(contents, filepath)
          }}
          onStop={run.stopRun}
          onTest={async () => {
            // oxlint-disable-next-line i18next/no-literal-string -- internal state value
            setLastOutputKind("test")
            const testedFiles = editorFiles
            const outcome = await test.runTests(filepath, contents)
            onTestRunFinished(testedFiles, outcome)
          }}
          onReset={startingFiles === null ? undefined : () => void confirmReset()}
          resetDisabled={isAtStart || isRunning || test.testInProgress}
        />
      ) : (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox className={notPythonNoteCss} tone="neutral">
          {t("browser-file-not-runnable", { file: filepath.split("/").at(-1) ?? filepath })}
        </Infobox>
      )}
      {showRunOutput && (
        <OutputPanel title={runTitle} busy={isRunning && !run.waitingForInput}>
          <RunOutputContent
            segments={run.segments}
            runExecuting={run.runExecuting}
            runFinished={run.runFinished}
            runError={run.runError}
            waitingForInput={run.waitingForInput}
            stdinPrompt={run.stdinPrompt}
            submitStdinLine={run.submitStdinLine}
          />
        </OutputPanel>
      )}
      {showTestOutput && (
        <OutputPanel
          title={test.testInProgress ? t("running-tests") : t("test-results")}
          busy={test.testInProgress}
        >
          {testReport !== null && (
            <TestResultsContent
              report={testReport}
              isOutdated={testIsOutdated}
              sendGate={sendGate}
              isSubmitAvailable={isSubmitAvailable}
              onAllowSendingAnyway={() => onAllowSendingAnyway(editorFiles)}
              pasteHelp={pasteHelp}
            />
          )}
        </OutputPanel>
      )}
      <VisuallyHidden elementType={LIVE_REGION_ELEMENT} role="status">
        {announcement}
      </VisuallyHidden>
    </div>
  )
}

export default AnswerBrowserExercise
