"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import type { SisuRowCause } from "@/generated/api/types.generated"
import { Button, StatusText } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET } from "../constants"
import { BUTTON_LINK, BUTTON_MEDIUM } from "./sisuDisplay"

/** The likely cause of a partly registered row, in its status cell. */
const SisuCauseLine: React.FC<{
  cause: SisuRowCause | null | undefined
  /** Opens the row's Sisu data, for a known setup problem. */
  onOpen: () => void
}> = ({ cause, onOpen }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  switch (cause?.cause) {
    case "known_problem":
      return (
        <span>
          <Button
            variant={BUTTON_LINK}
            appearance={LINK_QUIET}
            size={BUTTON_MEDIUM}
            onClick={onOpen}
          >
            {t("credit-registration-sisu-setup-problem")}
          </Button>
        </span>
      )
    case "awaiting_study_plan":
      return <StatusText>{t("credit-registration-sisu-waiting-for-study-plan")}</StatusText>
    default:
      return null
  }
}

export default SisuCauseLine
