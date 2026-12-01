import { useTranslation } from "react-i18next"

import type { ViewSubmissionState } from "@/util/stateInterfaces"

import ArchiveErrorNotice from "./ArchiveErrorNotice"
import { sectionCss, sectionHeadingCss } from "./sectionStyles"
import SourceFiles from "./SourceFiles"

interface Props {
  state: ViewSubmissionState
  /** The model solution archive could not be read; `onRetry` reads it again. */
  loadFailed: boolean
  onRetry: () => void
}

/** The revealed model solution's student files; nothing until revealed. */
const ModelSolution: React.FC<Props> = ({ state, loadFailed, onRetry }) => {
  const { t } = useTranslation()
  if (state.model_solution_spec === null) {
    return null
  }
  return (
    <section className={sectionCss}>
      <h3 className={sectionHeadingCss}>{t("model-solution")}</h3>
      {loadFailed ? (
        <ArchiveErrorNotice message={t("model-solution-load-failed")} onRetry={onRetry} />
      ) : (
        <SourceFiles files={state.model_solution_files} publicSpec={state.public_spec} />
      )}
    </section>
  )
}

export default ModelSolution
