"use client"

import { css } from "@emotion/css"
import type { TFunction } from "i18next"
import type React from "react"

import { dateToString } from "@/shared-module/common/utils/time"
import { EmptyValue, type TableColumnDef } from "@/shared-module/components"
import { formatDuration, type ModuleRow } from "@/utils/moduleTimeline"

const COLUMN_ID = {
  MODULE: "module",
  STARTED: "started",
  COMPLETED: "completed",
  TIME_IN_MODULE: "timeInModule",
  SINCE_ENROLLED: "sinceEnrolled",
} as const

// Table glyphs (SCREAMING_CASE keeps them out of the i18next literal-string lint).
const STAR = "★"

export const moduleTimingLegendCss = css`
  margin: 0.25rem 0 0;
  color: var(--color-gray-500, #535a66);
  font-size: 0.85rem;
`

const formatStarted = (row: ModuleRow): React.ReactNode =>
  row.startedAt ? `${row.isBase ? `${STAR} ` : ""}${dateToString(row.startedAt)}` : <EmptyValue />

/**
 * The five per-module columns shared by both activity timelines. `moduleRowOf` picks the
 * `ModuleRow` out of the caller's row, so callers may prepend their own columns, such as a course column.
 */
export function moduleTimingColumns<Row extends object>(
  t: TFunction,
  moduleRowOf: (row: Row) => ModuleRow,
): TableColumnDef<Row>[] {
  return [
    {
      id: COLUMN_ID.MODULE,
      header: t("label-module"),
      cell: ({ row }) => moduleRowOf(row.original).name ?? t("default-module"),
    },
    {
      id: COLUMN_ID.STARTED,
      header: t("label-started"),
      cell: ({ row }) => formatStarted(moduleRowOf(row.original)),
    },
    {
      id: COLUMN_ID.COMPLETED,
      header: t("label-completed"),
      cell: ({ row }) => {
        const moduleRow = moduleRowOf(row.original)
        if (!moduleRow.completedAt) {
          return <EmptyValue />
        }
        return moduleRow.needsReview
          ? t("completed-review", { date: dateToString(moduleRow.completedAt) })
          : dateToString(moduleRow.completedAt)
      },
    },
    {
      id: COLUMN_ID.TIME_IN_MODULE,
      header: t("label-time-in-module"),
      cell: ({ row }) => {
        const moduleRow = moduleRowOf(row.original)
        if (moduleRow.moduleSeconds !== null) {
          return formatDuration(moduleRow.moduleSeconds, t)
        }
        return moduleRow.startedAt ? t("in-progress") : <EmptyValue />
      },
    },
    {
      id: COLUMN_ID.SINCE_ENROLLED,
      header: t("label-since-enrolled"),
      cell: ({ row }) => {
        const { sinceEnrollSeconds } = moduleRowOf(row.original)
        return sinceEnrollSeconds !== null ? formatDuration(sinceEnrollSeconds, t) : <EmptyValue />
      },
    },
  ]
}
