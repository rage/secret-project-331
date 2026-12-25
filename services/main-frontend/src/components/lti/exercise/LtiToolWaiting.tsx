"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"

/** Tells a learner without a score where the points will come from. */
const LtiToolWaiting: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  return <div>{t("exercise-points-wait-for-tool")}</div>
}

export default LtiToolWaiting
