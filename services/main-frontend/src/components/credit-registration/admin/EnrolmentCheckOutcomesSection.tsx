"use client"

import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import type { EnrolmentCheckFindings } from "@/generated/api/types.generated"
import { SectionCard, Table } from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS, TABLE_STACK } from "../constants"
import { formatIntervalInWords } from "../durationWords"
import {
  enrolmentCheckGroupLabel,
  enrolmentCheckSourceLabel,
  enrolmentCheckStepLabel,
} from "./adminCreditRegistrationCopy"

/** What the checks found, by check schedule, check and what triggered them. */
const EnrolmentCheckOutcomesSection: React.FC<{ rows: EnrolmentCheckFindings[] }> = ({ rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <SectionCard
      title={t("credit-registration-heading-enrolment-check-outcomes")}
      titleId={headingId}
    >
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => `${row.enrolment_check_group}-${row.enrolment_check_step}-${row.source}`}
        rows={rows}
        emptyState={t("credit-registration-admin-no-enrolment-check-findings")}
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
            id: COLUMN_ID.source,
            header: t("credit-registration-admin-column-source"),
            meta: { minWidth: "9rem" },
            cell: ({ row: { original: row } }) => enrolmentCheckSourceLabel(t, row.source),
          },
          {
            id: COLUMN_ID.checks,
            header: t("credit-registration-admin-column-checks"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.check_count,
          },
          {
            id: COLUMN_ID.found,
            header: t("credit-registration-admin-column-found"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.found_count,
          },
          {
            id: COLUMN_ID.p50Detection,
            header: t("credit-registration-admin-column-p50-detection"),
            meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) =>
              row.p50_detection_secs === null || row.p50_detection_secs === undefined ? (
                <AbsentValue />
              ) : (
                formatIntervalInWords(t, row.p50_detection_secs)
              ),
          },
          {
            id: COLUMN_ID.p95Detection,
            header: t("credit-registration-admin-column-p95-detection"),
            meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) =>
              row.p95_detection_secs === null || row.p95_detection_secs === undefined ? (
                <AbsentValue />
              ) : (
                formatIntervalInWords(t, row.p95_detection_secs)
              ),
          },
        ]}
      />
    </SectionCard>
  )
}

export default EnrolmentCheckOutcomesSection
