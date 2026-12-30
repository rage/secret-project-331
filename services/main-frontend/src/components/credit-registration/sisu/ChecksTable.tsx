"use client"

import { css } from "@emotion/css"
import React, { useMemo, useState } from "react"
import { useTranslation } from "react-i18next"

import type { CheckSpec, SisuCatalogCheck } from "@/generated/api/types.generated"
import type { TableColumnDef, TableRowGroup } from "@/shared-module/components"
import {
  createTableColumnHelper,
  EmptyState,
  FilterChipGroup,
  Table,
} from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { CREDIT_REGISTRATION_NS, SINGLE_SELECTION } from "../constants"
import ProblemIcon from "./ProblemIcon"
import { sisuCheckMeaning, sisuCheckName } from "./sisuCopy"
import { EMPTY_INLINE, PASSED_GROUP } from "./sisuDisplay"
import {
  ALL_FILTERS,
  CHECK_STATUS_ORDER,
  type CheckStatus,
  type ChecksFilter,
  DEFAULT_FILTER,
  SHOW_ALL_FILTER,
} from "./sisuStatus"
import { sisuBlockCss, sisuBlockHeaderCss, sisuHeadingCss } from "./sisuStyles"

/** One check as a `ChecksTable` row. */
export interface ChecksTableRow {
  checkId: SisuCatalogCheck
  spec: CheckSpec
  status: CheckStatus
  /** Shown under the check's meaning when the row opens, e.g. the finding's evidence. */
  detail?: React.ReactNode
  /** Lands on the check's name, for a link to this row. */
  anchorId?: string
}

interface ChecksTableProps<Row extends ChecksTableRow> {
  /** Every check, in check order; the table groups them by status. */
  rows: Row[]
  /** Columns after the Check column. */
  columns: TableColumnDef<Row>[]
  /** Names the table for assistive tech, e.g. "Checks on AYTKT21018". */
  caption: string
  /** Beside the "Checks" heading, e.g. what the counts are counted in. */
  headingAside?: React.ReactNode
  /** Opens this check's row on first render, for a link that points at it. */
  openCheckId?: string | null
}

const headerCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3) var(--space-4);
`

const problemNameCss = css`
  font-weight: 500;
`

const detailCss = css`
  display: grid;
  gap: var(--space-3);
  max-width: 72ch;
  p {
    margin: 0;
  }
`

const isShown = (filter: ChecksFilter, status: CheckStatus): boolean =>
  filter === SHOW_ALL_FILTER || filter === DEFAULT_FILTER || filter === status

/**
 * A course code's or the whole system's checks in three status groups (Problems, Notes, Passed),
 * with filter chips over them. Passed checks fold into one stub row on the default Open filter.
 * Every row opens to the check's meaning and its `detail`.
 */
export function ChecksTable<Row extends ChecksTableRow>({
  rows,
  columns,
  caption,
  headingAside,
  openCheckId,
}: ChecksTableProps<Row>) {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  // A linked passed check is folded away on the default Open filter, so it opens on All.
  const [filter, setFilter] = useState<ChecksFilter>(() =>
    rows.find((row) => row.checkId === openCheckId)?.status === "passed"
      ? SHOW_ALL_FILTER
      : DEFAULT_FILTER,
  )

  const counts = useMemo(() => {
    const byStatus: Record<CheckStatus, number> = { problem: 0, note: 0, passed: 0 }
    for (const row of rows) {
      byStatus[row.status] += 1
    }
    return byStatus
  }, [rows])

  const sortedRows = useMemo(
    () =>
      rows.toSorted(
        (a, b) => CHECK_STATUS_ORDER.indexOf(a.status) - CHECK_STATUS_ORDER.indexOf(b.status),
      ),
    [rows],
  )
  const shownRows = useMemo(
    () => sortedRows.filter((row) => isShown(filter, row.status)),
    [filter, sortedRows],
  )

  const filterLabels: Record<ChecksFilter, string> = {
    open: t("credit-registration-sisu-checks-filter-open"),
    problem: t("credit-registration-sisu-checks-filter-problems"),
    note: t("credit-registration-sisu-checks-filter-notes"),
    passed: t("credit-registration-sisu-checks-filter-passed"),
    all: t("credit-registration-sisu-checks-filter-all"),
  }
  const filterCounts: Record<ChecksFilter, number> = {
    open: counts.problem + counts.note,
    problem: counts.problem,
    note: counts.note,
    passed: counts.passed,
    all: rows.length,
  }

  const groupLabels: Record<CheckStatus, string> = {
    problem: t("credit-registration-sisu-checks-group-problems"),
    note: t("credit-registration-sisu-checks-group-notes"),
    passed: t("credit-registration-sisu-checks-group-passed"),
  }
  const rowGroup = (row: Row): TableRowGroup => ({
    key: row.status,
    label: groupLabels[row.status],
    collapsedSummary: t("credit-registration-sisu-checks-passed-count", { count: counts.passed }),
    expandLabel: t("credit-registration-sisu-checks-show-all", { count: rows.length }),
  })

  const allColumns = useMemo<TableColumnDef<Row>[]>(() => {
    const columnHelper = createTableColumnHelper<Row>()
    return [
      columnHelper.display({
        id: COLUMN_ID.check,
        header: t("credit-registration-sisu-column-check"),
        meta: { grow: true, minWidth: "16rem", isRowHeader: true },
        cell: ({ row: { original } }) => (
          <span
            id={original.anchorId}
            className={original.status === "problem" ? problemNameCss : undefined}
          >
            {sisuCheckName(t, original.checkId)}
          </span>
        ),
      }),
      ...columns,
    ]
  }, [columns, t])

  return (
    <div className={sisuBlockCss}>
      <div className={headerCss}>
        <div className={sisuBlockHeaderCss}>
          <h3 className={sisuHeadingCss}>{t("credit-registration-sisu-checks-heading")}</h3>
          {headingAside}
        </div>
        <FilterChipGroup
          selectionMode={SINGLE_SELECTION}
          label={t("credit-registration-sisu-checks-filter-label")}
          value={filter}
          onChange={(value) => setFilter(value as ChecksFilter)}
          options={ALL_FILTERS.map((id) => ({
            id,
            label: filterLabels[id],
            count: filterCounts[id],
          }))}
        />
      </div>
      {shownRows.length === 0 ? (
        <EmptyState layout={EMPTY_INLINE} title={t("credit-registration-sisu-checks-none-shown")} />
      ) : (
        <Table
          caption={caption}
          columns={allColumns}
          rows={shownRows}
          rowKey={(row) => row.checkId}
          rowGroup={rowGroup}
          collapsedGroupKeys={filter === DEFAULT_FILTER ? [PASSED_GROUP] : []}
          onCollapsedGroupKeysChange={(collapsed) => {
            if (!collapsed.has(PASSED_GROUP)) {
              setFilter(SHOW_ALL_FILTER)
            }
          }}
          rowStatusIcon={(row) => (row.status === "problem" ? <ProblemIcon /> : null)}
          expandableRow={(row) => {
            const meaning = sisuCheckMeaning(t, row.checkId)
            return (
              <div className={detailCss}>
                {meaning && <p>{meaning}</p>}
                {row.detail}
              </div>
            )
          }}
          defaultExpandedRowKeys={openCheckId ? [openCheckId] : []}
          expandOnRowPress
        />
      )}
    </div>
  )
}
