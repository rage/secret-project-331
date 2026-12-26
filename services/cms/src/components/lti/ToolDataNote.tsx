"use client"

import React from "react"

import type { LtiAvailableTool } from "@/generated/api/types.generated"

import { useLtiTranslation } from "./useLtiTranslation"

/** Tells a teacher what a tool receives when a learner opens it. */
const ToolDataNote: React.FC<{ tool: LtiAvailableTool }> = ({ tool }) => {
  const { t } = useLtiTranslation()
  const personalData = () => {
    if (tool.shares_name && tool.shares_email) {
      return t("tool-block-data-name-and-email")
    }
    if (tool.shares_name) {
      return t("tool-block-data-name")
    }
    return tool.shares_email ? t("tool-block-data-email") : t("tool-block-data-not-personal")
  }
  return (
    <p>
      {t("tool-block-data-launch")} {personalData()}
    </p>
  )
}

export default ToolDataNote
