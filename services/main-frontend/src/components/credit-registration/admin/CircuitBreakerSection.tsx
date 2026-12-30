"use client"

import { cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import ScheduledTime from "@/components/credit-registration/ScheduledTime"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import {
  Badge,
  QueryResult,
  SectionCard,
  Table,
  metaCss,
  proseCss,
} from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS, QUIET_REFRESH, TABLE_STACK, TONE } from "../constants"
import { stackedCellCss } from "../styles"
import { suotarEndpointLabel } from "./adminCreditRegistrationCopy"
import { useCreditRegistrationPhases } from "./adminCreditRegistrationHooks"
import { breakerNextAttemptAt, breakerStatusLabel, breakerTargetLabel } from "./breakerStatus"

/** How each worker process's own circuit breakers last reported themselves. */
const CircuitBreakerSection: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const phasesQuery = useCreditRegistrationPhases()

  return (
    <SectionCard title={t("credit-registration-heading-circuit-breakers")}>
      <p className={cx(metaCss, proseCss)}>
        {t("credit-registration-admin-circuit-breakers-note")}
      </p>
      <QueryResult query={phasesQuery} refreshIndicator={QUIET_REFRESH}>
        {(list) => (
          <Table
            caption={t("credit-registration-heading-circuit-breakers")}
            responsive={TABLE_STACK}
            rowKey={(row) => `${row.process_name}/${row.target}`}
            rows={list.circuit_breakers}
            emptyState={t("credit-registration-admin-no-circuit-breakers")}
            columns={[
              {
                id: COLUMN_ID.process,
                header: t("credit-registration-admin-column-process"),
                meta: { minWidth: "10rem" },
                cell: ({ row: { original: row } }) => row.process_name,
              },
              {
                id: COLUMN_ID.target,
                header: t("credit-registration-admin-column-target"),
                meta: { minWidth: "9rem" },
                cell: ({ row: { original: row } }) => breakerTargetLabel(t, row.target),
              },
              {
                id: COLUMN_ID.status,
                header: t("label-status"),
                meta: { minWidth: "11rem" },
                cell: ({ row: { original: row } }) => {
                  const { status } = row
                  return (
                    <span className={stackedCellCss}>
                      {status === "closed" ? (
                        <span>{breakerStatusLabel(t, status)}</span>
                      ) : (
                        <Badge tone={status === "open" ? TONE.DANGER : TONE.WARNING} size="compact">
                          {breakerStatusLabel(t, status)}
                        </Badge>
                      )}
                      {status === "open" &&
                        row.open_for_secs !== null &&
                        row.open_for_secs !== undefined && (
                          <span className={metaCss}>
                            {t("credit-registration-admin-breaker-next-attempt-note")}{" "}
                            <ScheduledTime at={breakerNextAttemptAt(row.open_for_secs)} />
                          </span>
                        )}
                    </span>
                  )
                },
              },
              {
                id: COLUMN_ID.failures,
                header: t("credit-registration-admin-column-failures"),
                meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
                cell: ({ row: { original: row } }) => row.consecutive_failures,
              },
              {
                id: COLUMN_ID.tripCount,
                header: t("credit-registration-admin-column-trip-count"),
                meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
                cell: ({ row: { original: row } }) => row.trip_count,
              },
              {
                id: COLUMN_ID.pauses,
                header: t("credit-registration-admin-column-pauses"),
                meta: { grow: true, minWidth: "12rem" },
                cell: ({ row: { original: row } }) => (
                  <span className={stackedCellCss}>
                    {row.endpoints.map((endpoint) => (
                      <span key={endpoint}>{suotarEndpointLabel(t, endpoint)}</span>
                    ))}
                  </span>
                ),
              },
              {
                id: COLUMN_ID.recordedAt,
                header: t("credit-registration-admin-column-recorded-at"),
                meta: { minWidth: "8rem", nowrap: true },
                cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.updated_at} />,
              },
            ]}
          />
        )}
      </QueryResult>
    </SectionCard>
  )
}

export default CircuitBreakerSection
