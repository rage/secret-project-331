"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { useParams } from "next/navigation"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { ChangesetStatusBadge } from "@/components/agent-changesets/ChangesetStatusBadge"
import {
  AGENT_CHANGESETS_REFETCH_INTERVAL_MS,
  QUIET_REFRESH,
} from "@/components/agent-changesets/polling"
import { getAgentChangesetsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { ChangesetSummary } from "@/generated/api/types.generated"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { manageCourseAgentChangesetRoute } from "@/shared-module/common/utils/routes"
import { dateToString } from "@/shared-module/common/utils/time"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Badge,
  EmptyState,
  Link,
  QueryResult,
  RelativeTime,
  Table,
  TONE,
} from "@/shared-module/components"

const COLUMN_ID = {
  UPDATED: "updated",
  STATUS: "status",
  CHANGES: "changes",
} as const

function AgentChangesetsPage() {
  const params = useParams<{ id: string }>()
  const { t } = useTranslation()
  const changesetsQuery = useQuery({
    ...getAgentChangesetsOptions({ query: { course_id: params.id } }),
    refetchInterval: AGENT_CHANGESETS_REFETCH_INTERVAL_MS,
  })

  return (
    <div
      className={css`
        display: flex;
        flex-direction: column;
        gap: 1rem;
      `}
    >
      <VisuallyHidden>
        <h1>{t("agent-changesets-caption")}</h1>
      </VisuallyHidden>
      <p>{t("agent-changesets-description")}</p>
      <QueryResult
        query={changesetsQuery}
        refreshIndicator={QUIET_REFRESH}
        emptyFallback={
          <EmptyState title={t("agent-changesets-empty")} hint={t("agent-changesets-empty-hint")} />
        }
      >
        {(changesets) => (
          <Table<ChangesetSummary>
            caption={t("agent-changesets-caption")}
            data-testid="agent-changesets-table"
            // oxlint-disable-next-line i18next/no-literal-string
            responsive="stack"
            rows={changesets}
            rowKey={(summary) => summary.changeset.id}
            columns={[
              {
                id: COLUMN_ID.UPDATED,
                header: t("agent-changesets-column-updated"),
                cell: ({ row }) => (
                  <Link
                    href={manageCourseAgentChangesetRoute(params.id, row.original.changeset.id)}
                    data-testid="agent-changeset-link"
                  >
                    <RelativeTime at={row.original.changeset.updated_at} />
                  </Link>
                ),
                meta: { nowrap: true },
              },
              {
                id: COLUMN_ID.STATUS,
                header: t("agent-changesets-column-status"),
                cell: ({ row }) => <ChangesetStatusBadge status={row.original.changeset.status} />,
              },
              {
                id: COLUMN_ID.CHANGES,
                header: t("agent-changesets-column-changes"),
                cell: ({ row }) => (
                  <span
                    className={css`
                      display: inline-flex;
                      flex-wrap: wrap;
                      gap: 0.5rem;
                      align-items: center;
                    `}
                  >
                    {t("agent-changes-count", { count: row.original.entities.length })}
                    {row.original.has_risky_changes && (
                      <Badge tone={TONE.WARNING}>{t("agent-affects-students")}</Badge>
                    )}
                    {row.original.is_expiring_soon && (
                      <Badge tone={TONE.WARNING}>
                        {t("agent-expires-at", {
                          time: dateToString(row.original.changeset.expires_at),
                        })}
                      </Badge>
                    )}
                  </span>
                ),
                meta: { grow: true },
              },
            ]}
          />
        )}
      </QueryResult>
    </div>
  )
}

export default withErrorBoundary(withSignedIn(AgentChangesetsPage))
