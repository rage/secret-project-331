"use client"

import { css } from "@emotion/css"
import { CheckCircle, Clock, XmarkCircle } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { useStatusJobs } from "@/hooks/useStatusJobs"
import { baseTheme } from "@/shared-module/common/styles"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  SUCCEEDED: "succeeded",
  FAILED: "failed",
  ACTIVE: "active",
} as const

const iconRowCss = css`
  display: flex;
  align-items: center;
  gap: 0.5rem;
`

const StatusJobs: React.FC = () => {
  const { t } = useTranslation()
  const statusJobsQuery = useStatusJobs()

  return (
    <QueryResult query={statusJobsQuery} emptyFallback={<p>{t("status-no-jobs-found")}</p>}>
      {(jobs) => (
        <Table
          caption={t("status-jobs")}
          rows={jobs}
          rowKey={(job) => job.name}
          className={css`
            margin-top: 1rem;
          `}
          columns={[
            { id: COLUMN_ID.NAME, header: t("status-name"), cell: ({ row }) => row.original.name },
            {
              id: COLUMN_ID.SUCCEEDED,
              header: t("status-succeeded"),
              cell: ({ row }) => (
                <div className={iconRowCss}>
                  {(row.original.succeeded ?? 0) > 0 && (
                    <CheckCircle size={16} color={baseTheme.colors.green[600]} />
                  )}
                  <span
                    className={css`
                      color: ${baseTheme.colors.green[600]};
                      font-weight: ${(row.original.succeeded ?? 0) > 0 ? "600" : "normal"};
                    `}
                  >
                    {row.original.succeeded ?? 0}
                  </span>
                </div>
              ),
            },
            {
              id: COLUMN_ID.FAILED,
              header: t("status-failed-count"),
              cell: ({ row }) => {
                const hasFailures = (row.original.failed ?? 0) > 0
                return (
                  <div className={iconRowCss}>
                    {hasFailures && <XmarkCircle size={16} color={baseTheme.colors.red[600]} />}
                    <span
                      className={css`
                        color: ${baseTheme.colors.red[600]};
                        font-weight: ${hasFailures ? "600" : "normal"};
                      `}
                    >
                      {row.original.failed ?? 0}
                    </span>
                  </div>
                )
              },
            },
            {
              id: COLUMN_ID.ACTIVE,
              header: t("status-active"),
              cell: ({ row }) => {
                const isActive = (row.original.active ?? 0) > 0
                return (
                  <div className={iconRowCss}>
                    {isActive && <Clock size={16} color={baseTheme.colors.blue[700]} />}
                    <span
                      className={css`
                        color: ${baseTheme.colors.blue[700]};
                        font-weight: ${isActive ? "600" : "normal"};
                      `}
                    >
                      {row.original.active ?? 0}
                    </span>
                  </div>
                )
              },
            },
          ]}
        />
      )}
    </QueryResult>
  )
}

export default StatusJobs
