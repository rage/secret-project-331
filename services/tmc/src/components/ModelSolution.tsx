import { useTranslation } from "react-i18next"

import { Infobox } from "@/shared-module/components/components/Infobox"
import { LoadingRegion } from "@/shared-module/components/components/LoadingRegion"
import type { ViewSubmissionState } from "@/util/stateInterfaces"
import { filesShownFor } from "@/util/studentFiles"

import ArchiveErrorNotice from "./ArchiveErrorNotice"
import SourceFiles from "./SourceFiles"

interface Props {
  state: ViewSubmissionState
  /** The model solution archive could not be read; `onRetry` reads it again. */
  loadFailed: boolean
  onRetry: () => void
}

/** The revealed model solution's student files, for its tab; nothing until revealed. */
const ModelSolution: React.FC<Props> = ({ state, loadFailed, onRetry }) => {
  const { t } = useTranslation()
  if (state.model_solution_spec === null) {
    return null
  }
  if (loadFailed) {
    // oxlint-disable-next-line i18next/no-literal-string -- archive error kind
    return <ArchiveErrorNotice error="model-solution" onRetry={onRetry} />
  }
  const solution = state.model_solution_files
  if (solution.status !== "read") {
    return <LoadingRegion label={t("model-solution-loading")} showLabel minHeight={96} />
  }
  if (filesShownFor(solution.files, state.public_spec).length === 0) {
    // oxlint-disable-next-line i18next/no-literal-string -- tone name
    return <Infobox tone="info">{t("model-solution-no-files")}</Infobox>
  }
  return (
    <SourceFiles
      files={solution.files}
      publicSpec={state.public_spec}
      label={t("model-solution-files")}
    />
  )
}

export default ModelSolution
