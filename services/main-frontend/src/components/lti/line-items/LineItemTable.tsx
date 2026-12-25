"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiCourseLineItem } from "@/generated/api/types.generated"
import { formatNumber } from "@/shared-module/common/utils/numbers"
import { exerciseSubmissionsRoute } from "@/shared-module/common/utils/routes"
import { Button, Link, Table } from "@/shared-module/components"

import { lineItemName } from "./lineItemName"
import { ALIGN_END, COLUMN } from "./tableConstants"

const LineItemName: React.FC<{ lineItem: LtiCourseLineItem }> = ({ lineItem }) => {
  const { t } = useTranslation(LTI_NS)
  const name = lineItemName(t, lineItem)
  return lineItem.exercise_id ? (
    <Link href={exerciseSubmissionsRoute(lineItem.exercise_id)}>{name}</Link>
  ) : (
    name
  )
}

interface LineItemTableProps {
  lineItems: LtiCourseLineItem[]
  caption: string
  onShowLog: (lineItem: LtiCourseLineItem) => void
}

const LineItemTable: React.FC<LineItemTableProps> = ({ lineItems, caption, onShowLog }) => {
  const { t, i18n } = useTranslation(LTI_NS)
  return (
    <Table
      caption={caption}
      responsive="stack"
      rowKey={(row) => row.id}
      rows={lineItems}
      columns={[
        {
          id: COLUMN.exercise,
          header: t("line-item-exercise"),
          meta: { grow: true },
          cell: ({ row: { original: row } }) => <LineItemName lineItem={row} />,
        },
        {
          id: COLUMN.tool,
          header: t("common-tool"),
          cell: ({ row: { original: row } }) => row.tool_name,
        },
        {
          id: COLUMN.maximum,
          header: t("line-item-maximum"),
          meta: { align: ALIGN_END },
          cell: ({ row: { original: row } }) => formatNumber(row.score_maximum, i18n.language),
        },
        {
          id: COLUMN.entries,
          header: t("line-item-log-entries"),
          meta: { align: ALIGN_END },
          cell: ({ row: { original: row } }) => formatNumber(row.log_entry_count, i18n.language),
        },
        {
          id: COLUMN.log,
          header: t("line-item-log"),
          cell: ({ row: { original: row } }) =>
            row.log_entry_count === 0 ? (
              t("line-item-log-empty")
            ) : (
              <Button
                variant="tertiary"
                size="small"
                aria-label={t("line-item-show-log-of", { name: lineItemName(t, row) })}
                onClick={() => onShowLog(row)}
              >
                {t("line-item-show-log")}
              </Button>
            ),
        },
      ]}
    />
  )
}

export default LineItemTable
