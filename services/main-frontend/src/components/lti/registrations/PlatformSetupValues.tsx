"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { getLtiPlatformSetupValuesOptions } from "@/generated/api/@tanstack/react-query.generated"
import { QueryResult } from "@/shared-module/components"

import SetupValuesPanel from "./SetupValuesPanel"

/** What to copy into the platform; the same for every platform. */
const PlatformSetupValues: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const setup = useQuery(getLtiPlatformSetupValuesOptions())

  return (
    <QueryResult query={setup}>
      {(values) => (
        <SetupValuesPanel
          title={t("registration-setup-values-platform")}
          items={[
            { label: t("registration-tool-url"), value: values.launch_url },
            { label: t("registration-domain"), value: new URL(values.launch_url).host },
            { label: t("registration-login-url"), value: values.login_url },
            { label: t("registration-redirect-uris"), value: values.launch_url },
            { label: t("registration-jwks-url"), value: values.jwks_url },
            {
              label: t("registration-deep-linking-url"),
              hint: t("registration-deep-linking-url-hint"),
              value: values.deep_linking_url,
            },
            { label: t("registration-custom-parameter"), value: values.custom_parameter },
          ]}
        />
      )}
    </QueryResult>
  )
}

export default PlatformSetupValues
