import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import type { ViewSubmissionState } from "@/util/stateInterfaces"

import GradingFeedback from "./GradingFeedback"
import SourceFiles from "./SourceFiles"

interface Props {
  state: ViewSubmissionState
}

const linkCss = css`
  color: var(--link-fg);
  text-underline-offset: 0.15em;

  &:hover {
    color: var(--link-fg-hover);
  }
`

const ViewSubmission: React.FC<React.PropsWithChildren<Props>> = ({ state }) => {
  const { t } = useTranslation()
  return (
    <>
      <SourceFiles files={state.submitted_files} publicSpec={state.public_spec} />
      {state.submitted_archive_url !== null && (
        <p>
          <a className={linkCss} href={state.submitted_archive_url}>
            {t("download-answer-files")}
          </a>
        </p>
      )}
      <GradingFeedback grading={state.grading} showMessage />
    </>
  )
}

export default ViewSubmission
