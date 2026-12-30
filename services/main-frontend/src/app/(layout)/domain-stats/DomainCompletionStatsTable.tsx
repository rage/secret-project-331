"use client"

import type { UseQueryResult } from "@tanstack/react-query"
import { useTranslation } from "react-i18next"

import type { DomainCompletionStats } from "@/generated/api/types.generated"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { Button, QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  EMAIL_DOMAIN: "emailDomain",
  TOTAL_COMPLETIONS: "totalCompletions",
  UNIQUE_USERS: "uniqueUsers",
  REGISTERED_PERCENTAGE: "registeredPercentage",
  REGISTERED_COMPLETIONS: "registeredCompletions",
  UNREGISTERED_COMPLETIONS: "unregisteredCompletions",
  USERS_WITH_REGISTERED: "usersWithRegistered",
  USERS_WITH_UNREGISTERED: "usersWithUnregistered",
  REGISTERED_ECTS: "registeredEcts",
  UNREGISTERED_ECTS: "unregisteredEcts",
  ACTIONS: "actions",
} as const

interface DomainCompletionStatsTableProps {
  query: UseQueryResult<DomainCompletionStats[]>
  onDomainSelect: (domain: string) => void
}

const DomainCompletionStatsTable: React.FC<DomainCompletionStatsTableProps> = ({
  query,
  onDomainSelect,
}) => {
  const { t } = useTranslation()

  const renderTable = (data: DomainCompletionStats[]) => (
    <Table
      caption={t("email-domain")}
      rows={data}
      rowKey={(domain) => domain.email_domain}
      columns={[
        {
          id: COLUMN_ID.EMAIL_DOMAIN,
          header: t("email-domain"),
          cell: ({ row }) => row.original.email_domain,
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
          cell: ({ row }) => `${row.original.registered_completion_percentage?.toFixed(2) || "-"}%`,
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
        {
          id: COLUMN_ID.ACTIONS,
          header: t("actions"),
          cell: ({ row }) => (
            <Button
              variant="secondary"
              size="small"
              onClick={() => onDomainSelect(row.original.email_domain)}
            >
              {t("view-courses")}
            </Button>
          ),
        },
      ]}
    />
  )

  return (
    <QueryResult query={query} treatEmptyAsData>
      {(data) => renderTable(data)}
    </QueryResult>
  )
}

export default withErrorBoundary(DomainCompletionStatsTable)
