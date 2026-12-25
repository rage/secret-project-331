"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiErrorCode } from "@/generated/api/types.generated"
import { DescriptionList } from "@/shared-module/components"

/** What support needs to find the attempt in the launch log. */
const ErrorReference: React.FC<{ errorCode: LtiErrorCode; referenceId: string | null }> = ({
  errorCode,
  referenceId,
}) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <DescriptionList
      items={[
        { label: t("common-error-code"), value: errorCode },
        ...(referenceId ? [{ label: t("link-error-reference"), value: referenceId }] : []),
      ]}
    />
  )
}

export default ErrorReference
