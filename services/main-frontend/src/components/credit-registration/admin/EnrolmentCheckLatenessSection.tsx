"use client"

import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import type { EnrolmentCheckLateness } from "@/generated/api/types.generated"
import { SectionCard, Table } from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS, TABLE_STACK } from "../constants"
import { formatIntervalInWords } from "../durationWords"
import { noteCss } from "../styles"
import { enrolmentCheckGroupLabel, enrolmentCheckStepLabel } from "./adminCreditRegistrationCopy"

/** How late the scheduled checks ran against their due time, by check schedule and check. */
const EnrolmentCheckLatenessSection: React.FC<{
  rows: EnrolmentCheckLateness[]
  veryLateAfterSecs: number
}> = ({ rows, veryLateAfterSecs }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <SectionCard
      title={t("credit-registration-heading-enrolment-check-lateness")}
      titleId={headingId}
    >
      <p className={noteCss}>
        {t("credit-registration-admin-enrolment-checks-very-late-note", {
          threshold: formatIntervalInWords(t, veryLateAfterSecs),
        })}
      </p>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => `${row.enrolment_check_group}-${row.enrolment_check_step}`}
        rows={rows}
        emptyState={t("credit-registration-admin-no-enrolment-checks-in-window")}
        columns={[
          {
            id: COLUMN_ID.checkSchedule,
            header: t("credit-registration-admin-column-check-schedule"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) =>
              enrolmentCheckGroupLabel(t, row.enrolment_check_group),
          },
          {
            id: COLUMN_ID.check,
            header: t("credit-registration-admin-column-check"),
            meta: { minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) =>
              enrolmentCheckStepLabel(t, row.enrolment_check_step),
          },
          {
            id: COLUMN_ID.checks,
            header: t("credit-registration-admin-column-checks"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.check_count,
          },
          {
            id: COLUMN_ID.p50Late,
            header: t("credit-registration-admin-column-p50-late"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => formatIntervalInWords(t, row.p50_late_secs),
          },
          {
            id: COLUMN_ID.p95Late,
            header: t("credit-registration-admin-column-p95-late"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => formatIntervalInWords(t, row.p95_late_secs),
          },
          {
            id: COLUMN_ID.maxLate,
            header: t("credit-registration-admin-column-max-late"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => formatIntervalInWords(t, row.max_late_secs),
          },
          {
            id: COLUMN_ID.veryLate,
            header: t("credit-registration-admin-column-very-late"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.very_late_count,
          },
        ]}
      />
    </SectionCard>
  )
}

export default EnrolmentCheckLatenessSection
