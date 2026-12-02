import { css } from "@emotion/css"
import { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { Infobox } from "@/shared-module/components/components/Infobox"
import { LoadingRegion } from "@/shared-module/components/components/LoadingRegion"
import { parseFeedback } from "@/util/gradingFeedback"
import type { ViewSubmissionState } from "@/util/stateInterfaces"
import { styleErrorLines } from "@/util/styleErrors"

import GradingFeedback from "./GradingFeedback"
import GradingSummary, { type AnswerSource } from "./GradingSummary"
import ModelSolution from "./ModelSolution"
import { linkCss } from "./sectionStyles"
import SourceFiles, { filesShownFor } from "./SourceFiles"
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

/** Length of the shared trailing path, or 0 when one path is not the other's suffix. */
function pathMatchLength(a: string, b: string): number {
  if (a === b) {
    return Infinity
  }
  const [longer, shorter] = a.length > b.length ? [a, b] : [b, a]
  return longer.endsWith(`/${shorter}`) ? shorter.length : 0
}

/**
 * Maps each graded path to the one file it names: the exact match, else the longest suffix match.
 * A graded path may be relative to a folder of the file's path, or the reverse.
 */
export function linesByFilepath(
  linesByGradedPath: ReadonlyMap<string, ReadonlySet<number>>,
  filepaths: readonly string[],
): Map<string, ReadonlySet<number>> {
  const cited = new Map<string, ReadonlySet<number>>()
  for (const [gradedPath, lines] of linesByGradedPath) {
    let best: string | null = null
    let bestLength = 0
    for (const filepath of filepaths) {
      const length = pathMatchLength(gradedPath, filepath)
      if (length > bestLength) {
        best = filepath
        bestLength = length
      }
    }
    if (best !== null && !cited.has(best)) {
      cited.set(best, lines)
    }
  }
  return cited
}

interface Props {
  state: ViewSubmissionState
  /** The model solution archive could not be read; `onRetryModelSolution` reads it again. */
  modelSolutionLoadFailed: boolean
  onRetryModelSolution: () => void
}

/**
 * A sent answer: its result first, then its files and the grading's details, beside the model
 * solution once that is revealed.
 */
const ViewSubmission: React.FC<React.PropsWithChildren<Props>> = ({
  state,
  modelSolutionLoadFailed,
  onRetryModelSolution,
}) => {
  const { t } = useTranslation()
  // oxlint-disable-next-line i18next/no-literal-string -- answer source names
  const source: AnswerSource = state.public_spec.type === "editor" ? "vscode" : "browser"
  const feedbackJson = state.grading?.feedback_json
  const citedLines = useMemo(() => {
    return linesByFilepath(
      styleErrorLines(parseFeedback(feedbackJson)),
      state.submitted_files.map((file) => file.filepath),
    )
  }, [feedbackJson, state.submitted_files])

  const downloadLink = state.submitted_archive_url !== null && (
    <p className={downloadCss}>
      <a className={linkCss} href={state.submitted_archive_url}>
        {t("download-answer-files")}
      </a>
    </p>
  )

  const hasShownFiles = filesShownFor(state.submitted_files, state.public_spec).length > 0
  const showsNotice =
    state.submitted_files_status === "unreadable" ||
    (state.submitted_files_status === "read" && !hasShownFiles)

  const answer = (
    <>
      {state.submitted_files_status === "loading" && (
        <LoadingRegion label={t("submission-loading")} showLabel minHeight={120} />
      )}
      {showsNotice && (
        <>
          {/* oxlint-disable-next-line i18next/no-literal-string -- tone name */}
          <Infobox className={unreadableCss} tone="info">
            {state.submitted_files_status === "read"
              ? t("submission-no-files")
              : state.submitted_archive_url === null
                ? t("submission-unreadable")
                : `${t("submission-unreadable")} ${t("submission-download-instead")}`}
          </Infobox>
          {downloadLink}
        </>
      )}
      {state.submitted_files_status === "read" && hasShownFiles && (
        <>
          <SourceFiles
            files={state.submitted_files}
            publicSpec={state.public_spec}
            label={t("answer-files")}
            citedLines={citedLines}
          />
          {source === "vscode" && downloadLink}
        </>
      )}
      <GradingFeedback grading={state.grading} />
    </>
  )

  const isGraded = state.grading !== null && state.grading.grading_progress !== "Pending"
  return (
    <>
      <GradingSummary grading={state.grading} source={source} />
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
