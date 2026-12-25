"use client"

import React, { useContext } from "react"

import LtiToolLinkPicker from "@/components/lti/LtiToolLinkPicker"
import { useLtiTranslation } from "@/components/lti/useLtiTranslation"
import CourseContext from "@/contexts/CourseContext"

interface LtiToolTaskEditorProps {
  privateSpec: string | null
  onPrivateSpecChange: (privateSpec: string | null) => void
}

/** The spec of a task of an external tool, as in the backend's `lti_task_spec`. */
interface LtiTaskSpec {
  lti_tool_resource_link_id: string
}

const PLACEMENT = "exercise"

/** Chooses the external tool that provides an exercise. */
const LtiToolTaskEditor: React.FC<LtiToolTaskEditorProps> = ({
  privateSpec,
  onPrivateSpecChange,
}) => {
  const { t } = useLtiTranslation()
  const courseId = useContext(CourseContext)?.courseId
  const spec = privateSpec === null ? null : (JSON.parse(privateSpec) as LtiTaskSpec | null)
  const onLinkIdChange = (linkId: string | null) => {
    const newSpec: LtiTaskSpec | null = linkId ? { lti_tool_resource_link_id: linkId } : null
    onPrivateSpecChange(newSpec && JSON.stringify(newSpec))
  }

  if (!courseId) {
    return null
  }
  return (
    <>
      <LtiToolLinkPicker
        courseId={courseId}
        placement={PLACEMENT}
        linkId={spec?.lti_tool_resource_link_id ?? null}
        onLinkIdChange={onLinkIdChange}
      />
      <p>{t("exercise-late-scores")}</p>
    </>
  )
}

export default LtiToolTaskEditor
