import { useTranslation } from "react-i18next"

import type { ViewSubmissionState } from "@/util/stateInterfaces"

import { sectionCss, sectionHeadingCss } from "./sectionStyles"
import SourceFiles from "./SourceFiles"

interface Props {
  state: ViewSubmissionState
}

/** The revealed model solution's student files; nothing until revealed. */
const ModelSolution: React.FC<Props> = ({ state }) => {
  const { t } = useTranslation()
  if (state.model_solution_spec === null) {
    return null
  }
  return (
    <section className={sectionCss}>
      <h3 className={sectionHeadingCss}>{t("model-solution")}</h3>
      <SourceFiles files={state.model_solution_files} publicSpec={state.public_spec} />
    </section>
  )
}

export default ModelSolution
