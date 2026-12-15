"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { FilterChipGroup } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS } from "../constants"
import { HISTORY_RANGES } from "./historyChart"

const SINGLE_SELECTION = "single"

/** How many days of daily snapshots a history chart covers. */
const HistoryRangeChips: React.FC<{ days: number; onChange: (days: number) => void }> = ({
  days,
  onChange,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)

  return (
    <FilterChipGroup
      label={t("credit-registration-admin-history-length")}
      selectionMode={SINGLE_SELECTION}
      value={String(days)}
      onChange={(value) => onChange(Number(value))}
      options={HISTORY_RANGES.map((range) => ({
        id: String(range.days),
        label: t(range.labelKey),
      }))}
    />
  )
}

export default HistoryRangeChips
