"use client"

import { css } from "@emotion/css"
import { CheckCircle, Clock } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { useStatusCronJobs } from "@/hooks/useStatusCronJobs"
import { baseTheme } from "@/shared-module/common/styles"
import { dateToString } from "@/shared-module/common/utils/time"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  SCHEDULE: "schedule",
  LAST_SCHEDULE_TIME: "lastScheduleTime",
} as const

const iconRowCss = css`
  display: flex;
  align-items: center;
  gap: 0.5rem;
`

const nowrapCss = css`
  white-space: nowrap;
`

const StatusCronJobs: React.FC = () => {
  const { t } = useTranslation()
  const cronJobsQuery = useStatusCronJobs()

  return (
    <QueryResult query={cronJobsQuery} emptyFallback={<p>{t("status-no-cronjobs-found")}</p>}>
      {(cronJobs) => (
        <Table
          caption={t("status-cronjobs")}
          rows={cronJobs}
          rowKey={(cronJob) => cronJob.name}
          className={css`
            margin-top: 1rem;
          `}
          columns={[
            { id: COLUMN_ID.NAME, header: t("status-name"), cell: ({ row }) => row.original.name },
            {
              id: COLUMN_ID.SCHEDULE,
              header: t("status-schedule"),
              cell: ({ row }) => (
                <div className={iconRowCss}>
                  <Clock size={16} color={baseTheme.colors.blue[600]} />
                  <span>{row.original.schedule}</span>
                </div>
              ),
            },
            {
              id: COLUMN_ID.LAST_SCHEDULE_TIME,
              header: t("status-last-schedule-time"),
              cell: ({ row }) => (
                <div className={iconRowCss}>
                  {row.original.last_schedule_time && (
                    <CheckCircle size={16} color={baseTheme.colors.green[600]} />
                  )}
                  <span className={nowrapCss}>
                    {row.original.last_schedule_time
                      ? dateToString(row.original.last_schedule_time)
                      : t("status-never")}
                  </span>
                </div>
              ),
            },
          ]}
        />
      )}
    </QueryResult>
  )
}

export default StatusCronJobs
