"use client"

import { css } from "@emotion/css"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import type { SisuVersionSummary } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { createTableColumnHelper, StatusText, Table } from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { ALIGN_END, CREDIT_REGISTRATION_NS } from "../constants"
import { translateKey, widenedLookup } from "../labelFrom"
import { degreeMethodsLabel, sisuValidityLabel } from "./sisuCopy"
import { SISU_DOCUMENT, STATUS_PROBLEM } from "./sisuDisplay"
import SisuId from "./SisuId"
import SisuLinks from "./SisuLinks"
import { secondaryCss } from "./sisuStyles"
import SisuSubsection from "./SisuSubsection"
import { koriDocumentUrl, sisuCourseUnitStaffUrl, sisuCourseUnitStudentUrl } from "./sisuUrls"

const KNOWN_DOCUMENT_STATE_KEYS = {
  DRAFT: "credit-registration-sisu-version-state-draft",
  DELETED: "credit-registration-sisu-version-state-deleted",
} as const

const ACTIVE_DOCUMENT_STATE = "ACTIVE"

const currentCss = css`
  font-weight: 500;
`

const versionOrder = (a: SisuVersionSummary, b: SisuVersionSummary): number =>
  Number(b.is_current) - Number(a.is_current) ||
  (b.validity.start_date ?? "").localeCompare(a.validity.start_date ?? "")

/** A course code's stored course unit versions, the current one first. */
const VersionsSection: React.FC<{ versions: SisuVersionSummary[] }> = ({ versions }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const sorted = useMemo(() => versions.toSorted(versionOrder), [versions])

  const columns = useMemo<TableColumnDef<SisuVersionSummary>[]>(() => {
    const columnHelper = createTableColumnHelper<SisuVersionSummary>()
    return [
      columnHelper.display({
        id: COLUMN_ID.valid,
        header: t("credit-registration-sisu-column-valid"),
        meta: { isRowHeader: true, nowrap: true },
        cell: ({ row: { original } }) => (
          <span className={original.is_current ? currentCss : secondaryCss}>
            {sisuValidityLabel(t, original.validity)}
          </span>
        ),
      }),
      columnHelper.display({
        id: COLUMN_ID.state,
        header: t("credit-registration-sisu-column-state"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => {
          const state = original.document_state
          if (state && state !== ACTIVE_DOCUMENT_STATE) {
            const key = widenedLookup(KNOWN_DOCUMENT_STATE_KEYS, state)
            return (
              <StatusText tone={STATUS_PROBLEM}>{key ? translateKey(t, key) : state}</StatusText>
            )
          }
          return original.is_current ? (
            t("credit-registration-sisu-version-current")
          ) : (
            <span className={secondaryCss}>{t("credit-registration-sisu-version-ended")}</span>
          )
        },
      }),
      columnHelper.display({
        id: COLUMN_ID.degreeMethods,
        header: t("credit-registration-sisu-degree-methods"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => degreeMethodsLabel(t, original.degree_method_selection),
      }),
      columnHelper.display({
        id: COLUMN_ID.version,
        header: t("credit-registration-sisu-column-version"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => (
          <SisuId
            id={original.id}
            copyLabel={t("credit-registration-sisu-copy-version-id")}
            isShortened
          />
        ),
      }),
      columnHelper.display({
        id: COLUMN_ID.open,
        header: t("credit-registration-sisu-column-open"),
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) => (
          <SisuLinks
            staffUrl={sisuCourseUnitStaffUrl(original.id, original.first_curriculum_period_id)}
            studentUrl={sisuCourseUnitStudentUrl(original.id)}
            koriUrl={koriDocumentUrl(SISU_DOCUMENT.courseUnit, original.id)}
          />
        ),
      }),
    ]
  }, [t])

  return (
    <SisuSubsection
      heading={t("credit-registration-sisu-course-unit-versions")}
      caption={sorted[0]?.name}
    >
      {(headingId) => (
        <Table
          labelledBy={headingId}
          columns={columns}
          rows={sorted}
          rowKey={(version) => version.id}
          emptyState={t("credit-registration-sisu-no-versions")}
        />
      )}
    </SisuSubsection>
  )
}

export default VersionsSection
