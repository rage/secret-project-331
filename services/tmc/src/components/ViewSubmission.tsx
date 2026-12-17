import { css } from "@emotion/css"
import { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { usePasteLink } from "@/hooks/usePasteLink"
import { Button } from "@/shared-module/components/components/Button"
import { Infobox } from "@/shared-module/components/components/Infobox"
import { LoadingRegion } from "@/shared-module/components/components/LoadingRegion"
import { linesByFilepath } from "@/util/citedLines"
import { parseFeedback } from "@/util/gradingFeedback"
import type { PasteLink } from "@/util/paste"
import type { ExerciseFile, ViewSubmissionState } from "@/util/stateInterfaces"
import { filesShownFor } from "@/util/studentFiles"
import { styleErrorLines } from "@/util/styleErrors"

import GradingFeedback from "./GradingFeedback"
import GradingSummary, { type AnswerSource, hasFullPoints } from "./GradingSummary"
import ModelSolution from "./ModelSolution"
import PasteHelp from "./PasteHelp"
import SourceFiles from "./SourceFiles"
import SubmissionTabs from "./SubmissionTabs"

const downloadCss = css`
  margin: 0 0 var(--space-4);
`

const unreadableCss = css`
  margin-bottom: var(--space-3);
`

const vscodeNoteCss = css`
  margin-top: var(--space-5);
`

const NO_FILES: ExerciseFile[] = []

interface Props {
  state: ViewSubmissionState
  /** The model solution archive could not be read; `onRetryModelSolution` reads it again. */
  modelSolutionLoadFailed: boolean
  onRetryModelSolution: () => void
  createPaste: () => Promise<PasteLink>
  removePaste: (pasteId: string) => Promise<void>
  /** Asks the parent to download an answer file, by its id. */
  downloadAnswer: (fileId: string) => void
}

/**
 * A sent answer: its files, then the result and the grading's details, beside the model
 * solution once that is revealed.
 */
const ViewSubmission: React.FC<React.PropsWithChildren<Props>> = ({
  state,
  modelSolutionLoadFailed,
  onRetryModelSolution,
  createPaste,
  removePaste,
  downloadAnswer,
}) => {
  const { t } = useTranslation()
  const pasteLink = usePasteLink(createPaste, removePaste, state.submitted_archive_id)
  // oxlint-disable-next-line i18next/no-literal-string -- answer source names
  const source: AnswerSource = state.public_spec.type === "editor" ? "vscode" : "browser"
  const feedbackJson = state.grading?.feedback_json
  const submitted = state.submitted_files
  const submittedFiles = submitted.status === "read" ? submitted.files : NO_FILES
  const citedLines = useMemo(() => {
    return linesByFilepath(
      styleErrorLines(parseFeedback(feedbackJson)),
      submittedFiles.map((file) => file.filepath),
    )
  }, [feedbackJson, submittedFiles])

  const archiveId = state.submitted_archive_id
  // The host downloads through its own link; a missing one means the viewer may not download.
  const downloadLink = state.submitted_archive_download_url !== null && archiveId !== null && (
    <div className={downloadCss}>
      <Button variant="secondary" onPress={() => downloadAnswer(archiveId)}>
        {t("download-answer-files")}
      </Button>
    </div>
  )

  const hasShownFiles = filesShownFor(submittedFiles, state.public_spec).length > 0
  let notice: string | null = null
  if (submitted.status === "read" && !hasShownFiles) {
    notice = t("submission-no-files")
  } else if (submitted.status === "unreadable") {
    notice =
      state.submitted_archive_download_url === null
        ? t("submission-unreadable")
        : `${t("submission-unreadable")} ${t("submission-download-instead")}`
  }

  const grading = state.grading
  const offersHelp =
    state.can_create_paste &&
    grading !== null &&
    grading.grading_progress !== "Pending" &&
    grading.grading_progress !== "Failed" &&
    !hasFullPoints(grading)
  const answer = (
    <>
      {submitted.status === "loading" && (
        <LoadingRegion label={t("submission-loading")} showLabel minHeight={120} />
      )}
      {notice !== null && (
        <>
          {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
          <Infobox className={unreadableCss} tone="info">
            {notice}
          </Infobox>
          {downloadLink}
        </>
      )}
      {hasShownFiles && (
        <>
          <SourceFiles
            files={submittedFiles}
            publicSpec={state.public_spec}
            label={t("answer-files")}
            citedLines={citedLines}
          />
          {downloadLink}
        </>
      )}
      <GradingSummary grading={state.grading} source={source} />
      <GradingFeedback grading={state.grading} />
      {offersHelp && (
        // oxlint-disable-next-line i18next/no-literal-string -- status name
        <PasteHelp pasteLink={pasteLink} />
      )}
    </>
  )

  const isGraded = state.grading !== null && state.grading.grading_progress !== "Pending"
  return (
    <>
      {state.model_solution_spec === null ? (
        answer
      ) : (
        <SubmissionTabs
          answer={answer}
          modelSolution={
            <ModelSolution
              state={state}
              loadFailed={modelSolutionLoadFailed}
              onRetry={onRetryModelSolution}
            />
          }
        />
      )}
      {/* The host's Try again cannot send an answer from Visual Studio Code; this says what it does. */}
      {source === "vscode" && isGraded && (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox className={vscodeNoteCss} tone="info">
          {t("vscode-try-again-note")}
        </Infobox>
      )}
    </>
  )
}

export default ViewSubmission
