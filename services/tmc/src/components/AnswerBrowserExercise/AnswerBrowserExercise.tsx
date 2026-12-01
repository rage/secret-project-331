import React, { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { ConfirmDialog } from "@/shared-module/components/components/ConfirmDialog"
import { hasRunnableBrowserTest } from "@/util/sendGate"

import {
  ActionButtons,
  EditorSection,
  OutputPanel,
  RunOutputContent,
  TestResultsContent,
} from "./components"
import { useEditorState, usePythonWorker, useRunOutput, useTestRun } from "./hooks"
import { visuallyHiddenCss } from "./styles"
import type { AnswerBrowserExerciseProps } from "./types"

type OutputKind = "run" | "test"

const AnswerBrowserExercise: React.FC<React.PropsWithChildren<AnswerBrowserExerciseProps>> = ({
  publicSpec,
  initialState,
  startingFiles,
  onFilesChange,
  sendGate,
  onTestRunFinished,
  onAllowSendingAnyway,
  focusTestButtonRequest,
}) => {
  const { t } = useTranslation()
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false)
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

  const firstFile = editorFiles[0]
  if (firstFile === undefined) {
    return <div>{t("no-exercise-files")}</div>
  }

  const { filepath, contents } = firstFile
  const isPython = filepath.endsWith(".py")
  const isRunning = run.pyodideLoading || run.runExecuting
  const canTest = hasRunnableBrowserTest(publicSpec, filepath)
  const testReport = test.report
  const testIsOutdated = testReport !== null && testReport.contents !== contents

  const showTestOutput = lastOutputKind === "test" && (test.testInProgress || testReport !== null)
  const showRunOutput =
    lastOutputKind === "run" &&
    (isRunning || run.runFinished || run.segments.length > 0 || run.runError !== null)

  const runTitle = run.waitingForInput
    ? t("waiting-for-input")
    : run.pyodideLoading
      ? t("loading-pyodide")
      : run.runExecuting
        ? t("running")
        : t("output")

  // Read out by screen readers when it changes; errors announce themselves as alerts.
  const announcement = (() => {
    if (lastOutputKind === "test") {
      if (test.testInProgress) {
        return t("running-tests")
      }
      if (testReport?.results) {
        const results = testReport.results.testResults
        const passed = results.filter((result) => result.successful).length
        return passed === results.length
          ? t("tests-all-passed")
          : t("tests-some-failed", { passed, total: results.length })
      }
      const problem = testReport?.problem
      if (problem) {
        return problem.kind === "unavailable"
          ? t("tests-unavailable")
          : problem.kind === "timed-out"
            ? t("tests-timed-out")
            : t("tests-could-not-run")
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
      />
      {isPython && (
        <ActionButtons
          isRunning={isRunning}
          // Run and Test share one Python worker, so neither may start while the other is busy.
          runDisabled={test.testInProgress}
          testDisabled={!canTest}
          testInProgress={test.testInProgress}
          testBusyReason={
            test.testInProgress ? t("running-tests") : isRunning ? t("running") : null
          }
          testUnavailable={!canTest}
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
          onReset={startingFiles === null ? undefined : () => setResetConfirmOpen(true)}
          resetDisabled={isAtStart || isRunning || test.testInProgress}
        />
      )}
      {startingFiles !== null && (
        <ConfirmDialog
          open={resetConfirmOpen}
          onClose={() => setResetConfirmOpen(false)}
          title={t("reset-confirm-title")}
          description={t("reset-confirm-message")}
          confirmLabel={t("reset-confirm-button")}
          isDestructive
          onConfirm={() => {
            resetToStart()
            run.clearOutput()
            test.clearReport()
            setLastOutputKind(null)
            setResetConfirmOpen(false)
          }}
        />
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
              onAllowSendingAnyway={() => onAllowSendingAnyway(editorFiles)}
            />
          )}
        </OutputPanel>
      )}
      {/* oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- a live region; <output> would be read as a form control */}
      <div role="status" className={visuallyHiddenCss}>
        {announcement}
      </div>
    </div>
  )
}

export default AnswerBrowserExercise
