"use client"

import { css } from "@emotion/css"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import type { CheckSpec, SisuCatalogCheck } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { createTableColumnHelper, Link, RelativeTime, Table } from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { ALIGN_END, CREDIT_REGISTRATION_NS, LINK_QUIET, TIME_DATE } from "../constants"
import ProblemIcon from "./ProblemIcon"
import type { ProblemRelation } from "./problemRelation"
import { affectsColumn } from "./sisuColumns"
import { sisuCheckName, type SisuSubjectLabel } from "./sisuCopy"
import { secondaryCss } from "./sisuStyles"

/** One open confirmed problem on a course code. */
export interface ProblemListItem {
  checkId: SisuCatalogCheck
  spec: CheckSpec
  /** When the problem was first seen. */
  since: string
  /** Left out where the reader must not see Sisu ids. */
  subject?: SisuSubjectLabel | null
  /** Set when the list is about one registration. */
  relation?: ProblemRelation
  /** The problem's row among the course page's checks. */
  detailsHref?: string
}

interface ProblemListProps {
  items: ProblemListItem[]
  /** Id of the visible heading that names the list. */
  labelledBy: string
  /** Adds an Affects column, for a list not about one registration. */
  showsAffects?: boolean
}

const RELATION_RANK: Record<ProblemRelation, number> = {
  causes: 0,
  affects: 1,
  does_not_affect: 2,
}

const nameCss = css`
  font-weight: 500;
`

const subjectCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0 var(--space-2);
`

const causesCss = css`
  font-weight: 600;
`

/** Open confirmed problems on a course code, those that cause a registration's delay first. */
const ProblemList: React.FC<ProblemListProps> = ({ items, labelledBy, showsAffects = false }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const hasSubject = items.some((item) => item.subject)
  const hasRelation = items.some((item) => item.relation)
  const hasDetails = items.some((item) => item.detailsHref)

  const sorted = useMemo(
    () =>
      items.toSorted(
        (a, b) =>
          RELATION_RANK[a.relation ?? "affects"] - RELATION_RANK[b.relation ?? "affects"] ||
          a.since.localeCompare(b.since),
      ),
    [items],
  )

  const columns = useMemo<TableColumnDef<ProblemListItem>[]>(() => {
    const columnHelper = createTableColumnHelper<ProblemListItem>()
    const relationLabel: Record<ProblemRelation, string> = {
      causes: t("credit-registration-sisu-relation-causes"),
      affects: t("credit-registration-sisu-relation-affects"),
      does_not_affect: t("credit-registration-sisu-relation-does-not-affect"),
    }
    return [
      columnHelper.display({
        id: COLUMN_ID.check,
        header: t("credit-registration-sisu-column-check"),
        meta: { grow: true, minWidth: "14rem", isRowHeader: true },
        cell: ({ row: { original } }) => (
          <span className={nameCss}>{sisuCheckName(t, original.checkId)}</span>
        ),
      }),
      ...(hasSubject
        ? [
            columnHelper.display({
              id: COLUMN_ID.subject,
              header: t("credit-registration-sisu-column-subject"),
              meta: { minWidth: "10rem" },
              cell: ({ row: { original } }) =>
                original.subject ? (
                  <span className={subjectCss}>
                    <span>{original.subject.kind}</span>
                    {original.subject.name && (
                      <span className={secondaryCss}>{original.subject.name}</span>
                    )}
                  </span>
                ) : null,
            }),
          ]
        : []),
      ...(hasRelation
        ? [
            columnHelper.display({
              id: COLUMN_ID.relation,
              header: t("credit-registration-sisu-column-this-registration"),
              meta: { nowrap: true },
              cell: ({ row: { original } }) =>
                original.relation ? (
                  <span className={original.relation === "causes" ? causesCss : undefined}>
                    {relationLabel[original.relation]}
                  </span>
                ) : null,
            }),
          ]
        : []),
      ...(showsAffects ? [affectsColumn<ProblemListItem>(t)] : []),
      columnHelper.display({
        id: COLUMN_ID.since,
        header: t("credit-registration-sisu-column-since"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => (
          <RelativeTime at={original.since} absoluteTime={TIME_DATE} />
        ),
      }),
      ...(hasDetails
        ? [
            columnHelper.display({
              id: COLUMN_ID.details,
              header: t("credit-registration-sisu-column-open"),
              meta: { align: ALIGN_END, nowrap: true },
              cell: ({ row: { original } }) =>
                original.detailsHref ? (
                  <Link href={original.detailsHref} appearance={LINK_QUIET} prefetch={false}>
                    {t("credit-registration-sisu-details")}
                  </Link>
                ) : null,
            }),
          ]
        : []),
    ]
  }, [hasDetails, hasRelation, hasSubject, showsAffects, t])

  return (
    <Table
      labelledBy={labelledBy}
      columns={columns}
      rows={sorted}
      rowKey={(item) => item.checkId}
      rowStatusIcon={() => <ProblemIcon />}
      emptyState={null}
    />
  )
}

export default ProblemList
