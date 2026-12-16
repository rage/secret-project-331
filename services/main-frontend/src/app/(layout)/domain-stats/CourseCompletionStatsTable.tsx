"use client"

import type { UseQueryResult } from "@tanstack/react-query"
import { useId } from "react"
import { useTranslation } from "react-i18next"

import type { CourseCompletionStats } from "@/generated/api/types.generated"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  COURSE: "course",
  TOTAL_COMPLETIONS: "totalCompletions",
  UNIQUE_USERS: "uniqueUsers",
  REGISTERED_PERCENTAGE: "registeredPercentage",
  REGISTERED_COMPLETIONS: "registeredCompletions",
  UNREGISTERED_COMPLETIONS: "unregisteredCompletions",
  USERS_WITH_REGISTERED: "usersWithRegistered",
  USERS_WITH_UNREGISTERED: "usersWithUnregistered",
  REGISTERED_ECTS: "registeredEcts",
  UNREGISTERED_ECTS: "unregisteredEcts",
} as const

interface CourseCompletionStatsTableProps {
  query: UseQueryResult<CourseCompletionStats[]>
  domain: string
}

const CourseCompletionStatsTable: React.FC<CourseCompletionStatsTableProps> = ({
  query,
  domain,
}) => {
  const { t } = useTranslation()
  const headingId = useId()

  const renderTable = (data: CourseCompletionStats[]) => (
    <div>
      <h3 id={headingId}>
        {t("courses-completed-by-users-from")} {domain}
      </h3>
      <Table
        labelledBy={headingId}
        rows={data}
        rowKey={(course) => course.course_id}
        columns={[
          {
            id: COLUMN_ID.COURSE,
            header: t("course"),
            cell: ({ row }) => row.original.course_name,
          },
          {
            id: COLUMN_ID.TOTAL_COMPLETIONS,
            header: t("total-completions"),
            cell: ({ row }) => row.original.total_completions,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.UNIQUE_USERS,
            header: t("unique-users"),
            cell: ({ row }) => row.original.unique_users,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.REGISTERED_PERCENTAGE,
            header: t("registered-percentage"),
            cell: ({ row }) =>
              `${row.original.registered_completion_percentage?.toFixed(2) || "-"}%`,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.REGISTERED_COMPLETIONS,
            header: t("registered-completions"),
            cell: ({ row }) => row.original.registered_completions,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.UNREGISTERED_COMPLETIONS,
            header: t("unregistered-completions"),
            cell: ({ row }) => row.original.not_registered_completions,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.USERS_WITH_REGISTERED,
            header: t("users-with-registered"),
            cell: ({ row }) => row.original.users_with_some_registered_completions,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.USERS_WITH_UNREGISTERED,
            header: t("users-with-unregistered"),
            cell: ({ row }) => row.original.users_with_some_unregistered_completions,
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.REGISTERED_ECTS,
            header: t("registered-ects"),
            cell: ({ row }) => row.original.registered_ects_credits.toFixed(1),
            meta: { nowrap: false },
          },
          {
            id: COLUMN_ID.UNREGISTERED_ECTS,
            header: t("unregistered-ects"),
            cell: ({ row }) => row.original.not_registered_ects_credits.toFixed(1),
            meta: { nowrap: false },
          },
        ]}
      />
    </div>
  )

  return (
    <QueryResult query={query} treatEmptyAsData>
      {(data) => renderTable(data)}
    </QueryResult>
  )
}

export default withErrorBoundary(CourseCompletionStatsTable)
