"use client"

import { css } from "@emotion/css"
import { keepPreviousData, useQuery } from "@tanstack/react-query"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import { listLtiLineItemScoreLogOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { LtiScoreLogEntry } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { formatNumber } from "@/shared-module/common/utils/numbers"
import { Pagination, QueryResult, Table } from "@/shared-module/components"

import { outcomeText } from "./outcomes"
import { sentNumber } from "./sentNumber"
import { ALIGN_END, COLUMN } from "./tableConstants"

const ROWS_PER_PAGE = 20

const emailCss = css`
  display: block;
  overflow-wrap: anywhere;
`

const Learner: React.FC<{ entry: LtiScoreLogEntry }> = ({ entry: { learner } }) => {
  const { t } = useTranslation(LTI_NS)
  if (!learner) {
    return t("line-item-learner-not-in-course")
  }
  return (
    <>
      {formatUserName(learner)}
      <span className={emailCss}>{learner.email}</span>
    </>
  )
}

const SentScore: React.FC<{ entry: LtiScoreLogEntry }> = ({ entry }) => {
  const { t, i18n } = useTranslation(LTI_NS)
  if (typeof entry.score_given !== "number") {
    return t("line-item-no-score")
  }
  const given = sentNumber(entry.score_given, i18n.language)
  return typeof entry.score_maximum === "number"
    ? `${given} / ${sentNumber(entry.score_maximum, i18n.language)}`
    : given
}

interface ScoreLogProps {
  courseId: string
  lineItemId: string
}

/** The tool's scores that gave no points or took them away, and why. */
const ScoreLog: React.FC<ScoreLogProps> = ({ courseId, lineItemId }) => {
  const { t, i18n } = useTranslation(LTI_NS)
  const [page, setPage] = useState(1)
  const logQuery = useQuery({
    ...listLtiLineItemScoreLogOptions({
      path: { course_id: courseId, line_item_id: lineItemId },
      query: { page, limit: ROWS_PER_PAGE },
    }),
    placeholderData: keepPreviousData,
  })

  return (
    <QueryResult query={logQuery}>
      {(log) => (
        <>
          <p>{t("line-item-log-description")}</p>
          <p>{t("line-item-log-old-entries")}</p>
          <Table
            caption={t("line-item-log-title")}
            responsive="stack"
            rowKey={(row) => row.id}
            rows={log.data}
            emptyState={t("line-item-log-empty")}
            columns={[
              {
                id: COLUMN.learner,
                header: t("common-learner"),
                meta: { minWidth: "12rem" },
                cell: ({ row: { original: row } }) => <Learner entry={row} />,
              },
              {
                id: COLUMN.outcome,
                header: t("line-item-outcome"),
                meta: { grow: true, minWidth: "14rem" },
                cell: ({ row: { original: row } }) => outcomeText(t, row.outcome),
              },
              {
                id: COLUMN.score,
                header: t("line-item-score"),
                meta: { align: ALIGN_END, nowrap: true },
                cell: ({ row: { original: row } }) => <SentScore entry={row} />,
              },
              {
                id: COLUMN.times,
                header: t("line-item-times"),
                meta: { align: ALIGN_END },
                cell: ({ row: { original: row } }) =>
                  formatNumber(row.times_received, i18n.language),
              },
              {
                id: COLUMN.first,
                header: t("line-item-first"),
                cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.first_received_at} />,
              },
              {
                id: COLUMN.last,
                header: t("line-item-last"),
                cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.last_received_at} />,
              },
            ]}
          />
          <Pagination
            page={page}
            totalPages={log.total_pages}
            onPageChange={setPage}
            totalItems={log.total_count}
            itemsPerPage={ROWS_PER_PAGE}
          />
        </>
      )}
    </QueryResult>
  )
}

export default ScoreLog
