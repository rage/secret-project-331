"use client"

import { css } from "@emotion/css"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import type {
  SisuCheckDefinition,
  SisuCodeSetup,
  SisuFindingView,
} from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { createTableColumnHelper, JsonViewer, RelativeTime } from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { CREDIT_REGISTRATION_NS, TIME_DATE } from "../constants"
import { ChecksTable, type ChecksTableRow } from "./ChecksTable"
import { affectsColumn } from "./sisuColumns"
import { sisuSubjectLabel } from "./sisuCopy"
import { checkStatusOf, findingsByCheck } from "./sisuStatus"
import { secondaryCss } from "./sisuStyles"
import { sisuCheckAnchorId } from "./sisuUrls"

const evidenceCss = css`
  display: grid;
  gap: var(--space-3);
`

/** A check's row with the open findings behind it. */
interface CodeCheckRow extends ChecksTableRow {
  findings: SisuFindingView[]
}

/** A course code's checks with their findings' subjects and evidence. */
const ChecksSection: React.FC<{
  setup: SisuCodeSetup
  checks: SisuCheckDefinition[]
  moduleName: string | null
  openCheckId: string | null
}> = ({ setup, checks, moduleName, openCheckId }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const rows = useMemo<CodeCheckRow[]>(() => {
    const byCheck = findingsByCheck(setup.findings)
    return checks.map((check) => {
      const findings = byCheck.get(check.check_id) ?? []
      return {
        checkId: check.check_id,
        spec: check.spec,
        status: checkStatusOf(check.spec, findings.length > 0),
        findings,
        anchorId: sisuCheckAnchorId(setup.course_code, check.check_id),
        detail:
          findings.length > 0 ? (
            <div className={evidenceCss}>
              {findings.map((finding) => (
                <JsonViewer
                  key={finding.id}
                  value={finding.evidence}
                  label={t("credit-registration-sisu-evidence")}
                />
              ))}
            </div>
          ) : null,
      }
    })
  }, [checks, setup.course_code, setup.findings, t])

  const columns = useMemo<TableColumnDef<CodeCheckRow>[]>(() => {
    const columnHelper = createTableColumnHelper<CodeCheckRow>()
    return [
      columnHelper.display({
        id: COLUMN_ID.subject,
        header: t("credit-registration-sisu-column-subject"),
        meta: { minWidth: "12rem" },
        cell: ({ row: { original } }) => {
          const [first] = original.findings
          if (!first) {
            return null
          }
          const subject = sisuSubjectLabel(
            t,
            {
              subjectKind: first.spec.subject_kind,
              subjectId: first.subject_id,
              subjectValidity: first.subject_validity,
            },
            moduleName,
          )
          return (
            <span>
              {subject.kind}
              {subject.name && <span className={secondaryCss}> {subject.name}</span>}
              {original.findings.length > 1 && (
                <span className={secondaryCss}>
                  {" "}
                  {t("credit-registration-sisu-and-more", { count: original.findings.length - 1 })}
                </span>
              )}
            </span>
          )
        },
      }),
      affectsColumn<CodeCheckRow>(t),
      columnHelper.display({
        id: COLUMN_ID.since,
        header: t("credit-registration-sisu-column-since"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) =>
          original.findings[0] ? (
            <RelativeTime at={original.findings[0].first_seen_at} absoluteTime={TIME_DATE} />
          ) : null,
      }),
    ]
  }, [moduleName, t])

  return (
    <ChecksTable
      key={openCheckId ?? ""}
      rows={rows}
      columns={columns}
      caption={t("credit-registration-sisu-checks-on", { code: setup.course_code })}
      openCheckId={openCheckId}
    />
  )
}

export default ChecksSection
