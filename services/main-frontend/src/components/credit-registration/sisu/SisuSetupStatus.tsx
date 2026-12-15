"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { Badge, StatusText } from "@/shared-module/components"

import { BADGE_COMPACT, CREDIT_REGISTRATION_NS, TONE } from "../constants"
import type { SisuSetupState } from "./sisuCopy"
import { STATUS_PROBLEM } from "./sisuDisplay"

/**
 * A course code's Sisu setup in one cell: a badge for a problem count, a warning for a check that
 * failed, plain text otherwise. `isNotInSisuFlagged` marks "Not in Sisu" too, where nothing beside
 * it already does.
 */
const SisuSetupStatus: React.FC<{ state: SisuSetupState; isNotInSisuFlagged?: boolean }> = ({
  state,
  isNotInSisuFlagged = false,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  switch (state.kind) {
    case "problems":
      return (
        <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
          {t("credit-registration-sisu-problem-count", { count: state.count })}
        </Badge>
      )
    case "could_not_check":
      return (
        <StatusText tone={STATUS_PROBLEM}>
          {t("credit-registration-sisu-could-not-check")}
        </StatusText>
      )
    case "not_in_sisu":
      return (
        <StatusText tone={isNotInSisuFlagged ? STATUS_PROBLEM : TONE.NEUTRAL}>
          {t("credit-registration-sisu-not-in-sisu")}
        </StatusText>
      )
    case "ok":
      return <StatusText>{t("credit-registration-sisu-ok")}</StatusText>
    case "not_checked":
      return <StatusText>{t("credit-registration-sisu-not-checked")}</StatusText>
  }
}

export default SisuSetupStatus
