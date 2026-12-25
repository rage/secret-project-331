"use client"

import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { Notice } from "@/shared-module/components"

const StaleNotice: React.FC<{ message?: string }> = ({ message }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <div role="alert">
      <Notice tone="warning" title={message ?? t("registration-changed-reload")} />
    </div>
  )
}

export default StaleNotice
