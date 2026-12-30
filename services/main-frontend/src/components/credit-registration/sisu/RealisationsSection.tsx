"use client"

import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import type { TrackedRealisation } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { createTableColumnHelper, RelativeTime, Table } from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import {
  ALIGN_END,
  CREDIT_REGISTRATION_NS,
  type CreditRegistrationTFunction,
  TIME_DATE,
  TIME_IN_TITLE,
} from "../constants"
import CountText from "./CountText"
import SisuId from "./SisuId"
import SisuLinks from "./SisuLinks"
import { secondaryCss } from "./sisuStyles"
import SisuSubsection from "./SisuSubsection"
import { sisuRealisationStaffUrl, studiesServiceRealisationUrl } from "./sisuUrls"

const enrolmentKindsLabel = (
  t: CreditRegistrationTFunction,
  realisation: TrackedRealisation,
): string => {
  const hasDegree = realisation.degree_row_count > 0
  const hasOpenUniversity = realisation.open_university_row_count > 0
  if (hasDegree && hasOpenUniversity) {
    return t("credit-registration-sisu-enrolment-kind-both")
  }
  if (hasDegree) {
    return t("credit-registration-sisu-enrolment-kind-degree")
  }
  if (hasOpenUniversity) {
    return t("credit-registration-sisu-enrolment-kind-open-university")
  }
  return t("credit-registration-sisu-not-known")
}

/** The realisations a course code's students enrolled on, with how their registrations went. */
const RealisationsSection: React.FC<{ realisations: TrackedRealisation[]; code: string }> = ({
  realisations,
  code,
}) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const hasTotal = realisations.length > 1

  const columns = useMemo<TableColumnDef<TrackedRealisation>[]>(() => {
    const columnHelper = createTableColumnHelper<TrackedRealisation>()
    const countColumns = [
      {
        id: COLUMN_ID.registered,
        header: t("credit-registration-sisu-column-registered"),
        pick: (realisation: TrackedRealisation) => realisation.registered_row_count,
        isException: false,
      },
      {
        id: COLUMN_ID.partialOverdue,
        header: t("credit-registration-sisu-column-partly-registered-overdue"),
        pick: (realisation: TrackedRealisation) => realisation.partial_overdue_row_count,
        isException: true,
      },
      {
        id: COLUMN_ID.refused,
        header: t("credit-registration-sisu-column-refused"),
        pick: (realisation: TrackedRealisation) => realisation.refused_row_count,
        isException: true,
      },
    ].map(({ id, header, pick, isException }) =>
      columnHelper.display({
        id,
        header,
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) => (
          <CountText count={pick(original)} isException={isException} />
        ),
        ...(hasTotal
          ? {
              footer: () => (
                <CountText
                  count={realisations.reduce((sum, r) => sum + pick(r), 0)}
                  isException={isException}
                />
              ),
            }
          : {}),
      }),
    )
    return [
      columnHelper.display({
        id: COLUMN_ID.realisation,
        header: t("credit-registration-sisu-realisation"),
        meta: { isRowHeader: true, nowrap: true },
        cell: ({ row: { original } }) => (
          <SisuId
            id={original.realisation_id}
            copyLabel={t("credit-registration-sisu-copy-realisation-id")}
          />
        ),
        ...(hasTotal ? { footer: () => t("credit-registration-sisu-total") } : {}),
      }),
      columnHelper.display({
        id: COLUMN_ID.kind,
        header: t("credit-registration-sisu-enrolment-kind"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => enrolmentKindsLabel(t, original),
      }),
      columnHelper.display({
        id: COLUMN_ID.enrolled,
        header: t("credit-registration-sisu-column-enrolled"),
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) =>
          original.last_listed_enrolment_count === null ||
          original.last_listed_enrolment_count === undefined ? (
            <span className={secondaryCss}>{t("credit-registration-sisu-not-listed")}</span>
          ) : (
            <CountText count={original.last_listed_enrolment_count} />
          ),
      }),
      ...countColumns,
      columnHelper.display({
        id: COLUMN_ID.firstSeen,
        header: t("credit-registration-sisu-column-first-seen"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => (
          <RelativeTime at={original.first_seen_at} absoluteTime={TIME_DATE} />
        ),
      }),
      columnHelper.display({
        id: COLUMN_ID.lastListed,
        header: t("credit-registration-sisu-column-last-listed"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) =>
          original.last_listed_at ? (
            <RelativeTime at={original.last_listed_at} absoluteTime={TIME_IN_TITLE} />
          ) : (
            <span className={secondaryCss}>{t("credit-registration-sisu-not-listed")}</span>
          ),
      }),
      columnHelper.display({
        id: COLUMN_ID.open,
        header: t("credit-registration-sisu-column-open"),
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) => (
          <SisuLinks
            enrollmentsUrl={sisuRealisationStaffUrl(original.realisation_id)}
            studiesServiceUrl={studiesServiceRealisationUrl(original.realisation_id, i18n.language)}
          />
        ),
      }),
    ]
  }, [hasTotal, i18n.language, realisations, t])

  return (
    <SisuSubsection
      heading={t("credit-registration-sisu-realisations")}
      caption={t("credit-registration-sisu-realisations-used", { count: realisations.length })}
    >
      {(headingId) => (
        <Table
          labelledBy={headingId}
          columns={columns}
          rows={realisations}
          rowKey={(realisation) => realisation.realisation_id}
          emptyState={t("credit-registration-sisu-no-realisations", { code })}
        />
      )}
    </SisuSubsection>
  )
}

export default RealisationsSection
