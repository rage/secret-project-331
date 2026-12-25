"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { getLtiAdminSettingsOptions } from "@/generated/api/@tanstack/react-query.generated"
import { QueryResult } from "@/shared-module/components"

/** The pages for external tools exist only where the server lets courses open them. */
const LtiToolsLayout: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useTranslation(LTI_NS)
  const settings = useQuery(getLtiAdminSettingsOptions())
  return (
    <QueryResult query={settings}>
      {({ tools_enabled: toolsEnabled }) =>
        toolsEnabled ? children : <p>{t("registration-tools-off")}</p>
      }
    </QueryResult>
  )
}

export default LtiToolsLayout
