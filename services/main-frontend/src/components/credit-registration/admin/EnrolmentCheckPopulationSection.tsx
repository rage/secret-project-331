"use client"

import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import type { EnrolmentCheckPopulation } from "@/generated/api/types.generated"
import { SectionCard, Table } from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS, TABLE_STACK } from "../constants"
import { enrolmentCheckGroupLabel, enrolmentCheckStepLabel } from "./adminCreditRegistrationCopy"

/** How many registrations are on a check schedule, by schedule and check. */
const EnrolmentCheckPopulationSection: React.FC<{ rows: EnrolmentCheckPopulation[] }> = ({
  rows,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <SectionCard
      title={t("credit-registration-heading-enrolment-check-population")}
      titleId={headingId}
    >
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => `${row.enrolment_check_group}-${row.enrolment_check_step}`}
        rows={rows}
        emptyState={t("credit-registration-admin-no-enrolment-check-population")}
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
            id: COLUMN_ID.rows,
            header: t("credit-registration-admin-column-rows"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.row_count,
          },
          {
            id: COLUMN_ID.neverChecked,
            header: t("credit-registration-admin-column-never-checked"),
            meta: { align: ALIGN_END, minWidth: "8rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.never_checked_count,
          },
        ]}
      />
    </SectionCard>
  )
}

export default EnrolmentCheckPopulationSection
