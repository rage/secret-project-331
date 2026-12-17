"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { QueryResult, SectionCard, Table } from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS, QUIET_REFRESH, TABLE_STACK } from "../constants"
import { controlCss, codeValueCss, noteCss, stackedCellCss } from "../styles"
import { suotarEndpointLabel } from "./adminCreditRegistrationCopy"
import { useSuotarHealth } from "./adminCreditRegistrationHooks"
import { DAY_SECS, useWindowSecsParam, WindowSecsSelect } from "./WindowSecsSelect"

/** One row per study registry endpoint over the chosen window: how much we called it, and how it went. */
const EndpointSummarySection: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const healthQuery = useSuotarHealth()
  const { control, windowSecs } = useWindowSecsParam(DAY_SECS)

  return (
    <SectionCard
      title={t("credit-registration-heading-endpoints")}
      actions={
        <div className={controlCss}>
          <WindowSecsSelect control={control} />
        </div>
      }
    >
      <QueryResult query={healthQuery} refreshIndicator={QUIET_REFRESH}>
        {(health) => (
          <Table
            caption={t("credit-registration-heading-endpoints")}
            responsive={TABLE_STACK}
            rowKey={(row) => row.endpoint}
            rows={
              health.windows.find((window) => window.window_secs === windowSecs)?.endpoints ?? []
            }
            emptyState={t("credit-registration-admin-no-calls-in-window")}
            columns={[
              {
                id: COLUMN_ID.endpoint,
                header: t("label-endpoint"),
                meta: { minWidth: "12rem" },
                cell: ({ row: { original: row } }) => suotarEndpointLabel(t, row.endpoint),
              },
              {
                id: COLUMN_ID.calls,
                header: t("credit-registration-admin-column-calls"),
                meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
                cell: ({ row: { original: row } }) => row.call_count,
              },
              {
                id: COLUMN_ID.failedCalls,
                header: t("credit-registration-admin-column-failed-calls"),
                meta: { align: ALIGN_END, minWidth: "7rem" },
                cell: ({ row: { original: row } }) => row.failed_call_count,
              },
              {
                id: COLUMN_ID.errorItems,
                header: t("credit-registration-admin-column-error-items"),
                meta: { align: ALIGN_END, minWidth: "6rem" },
                cell: ({ row: { original: row } }) => row.error_item_count,
              },
              {
                id: COLUMN_ID.creditRegistrationP95Ms,
                header: t("label-credit-registration-p95-ms"),
                meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
                cell: ({ row: { original: row } }) => row.p95_duration_ms ?? <AbsentValue />,
              },
              {
                id: COLUMN_ID.creditRegistrationLastFailure,
                header: t("label-credit-registration-last-failure"),
                meta: { grow: true, minWidth: "9rem" },
                cell: ({ row: { original: row } }) => (
                  <span className={stackedCellCss}>
                    <ZonedTimestamp at={row.last_failure_at} />
                    {row.last_request_level_error_code && (
                      <span className={noteCss}>
                        {t("credit-registration-admin-request-error-code-label")}{" "}
                        <code className={codeValueCss}>{row.last_request_level_error_code}</code>
                      </span>
                    )}
                  </span>
                ),
              },
            ]}
          />
        )}
      </QueryResult>
    </SectionCard>
  )
}

export default EndpointSummarySection
