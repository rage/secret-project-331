"use client"

import { css } from "@emotion/css"
import React, { useEffect, useMemo, useState } from "react"
import { useTranslation } from "react-i18next"

import type { AdminCreditUnitCourseCode, SisuCodeSetup } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import {
  createTableColumnHelper,
  Link,
  QueryResult,
  RelativeTime,
  Table,
} from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { CREDIT_REGISTRATION_NS, LINK_QUIET, TIME_IN_TITLE } from "../constants"
import SisuCodeCard from "./SisuCodeCard"
import type { SisuSetupState } from "./sisuCopy"
import { useSisuCatalogChecks, useSisuCodeSetups } from "./sisuHooks"
import SisuSetupStatus from "./SisuSetupStatus"
import { codeSetupState } from "./sisuStatus"
import { secondaryCss } from "./sisuStyles"
import { courseCodeMatchKey, sisuSetupAnchorId } from "./sisuUrls"

const tableCss = css`
  max-width: 56rem;
`

/** One course code of the course, with the modules that carry it and its stored Sisu setup. */
export interface CourseSisuCode {
  code: string
  /** The modules' names joined; `null` for a default module or a mooc.fi code. */
  moduleName: string | null
  setup: SisuCodeSetup | undefined
}

/**
 * The course's distinct course codes with their stored Sisu setups, one query per code. Units
 * without a code are left out: there is nothing to look up in Sisu.
 */
export const useCourseSisuCodes = (
  units: readonly AdminCreditUnitCourseCode[],
): CourseSisuCode[] => {
  const byCode = useMemo(() => {
    const names = new Map<string, string[]>()
    for (const unit of units) {
      if (!unit.uh_course_code) {
        continue
      }
      const code = courseCodeMatchKey(unit.uh_course_code)
      const list = names.get(code) ?? []
      if (unit.course_module_name) {
        list.push(unit.course_module_name)
      }
      names.set(code, list)
    }
    return names
  }, [units])
  const codes = useMemo(() => [...byCode.keys()], [byCode])
  const queries = useSisuCodeSetups(codes)
  return codes.map((code, index) => {
    const names = byCode.get(code) ?? []
    return {
      code,
      moduleName: names.length > 0 ? names.join(", ") : null,
      setup: queries[index]?.data,
    }
  })
}

/** The course's codes at a glance, each linking to its card below. */
export const SisuCodesTable: React.FC<{ entries: CourseSisuCode[] }> = ({ entries }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const columns = useMemo<TableColumnDef<CourseSisuCode>[]>(() => {
    const columnHelper = createTableColumnHelper<CourseSisuCode>()
    return [
      columnHelper.display({
        id: COLUMN_ID.code,
        header: t("credit-registration-admin-course-code-label"),
        meta: { isRowHeader: true, nowrap: true },
        cell: ({ row: { original } }) => original.code,
      }),
      columnHelper.display({
        id: COLUMN_ID.module,
        header: t("credit-registration-sisu-column-module"),
        meta: { grow: true },
        cell: ({ row: { original } }) =>
          original.moduleName ?? (
            <span className={secondaryCss}>{t("credit-registration-sisu-default-module")}</span>
          ),
      }),
      columnHelper.display({
        id: COLUMN_ID.sisuSetup,
        header: t("credit-registration-sisu-column-sisu-setup"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) =>
          original.setup ? (
            <SisuSetupStatus state={codeSetupState(original.setup)} isNotInSisuFlagged />
          ) : null,
      }),
      columnHelper.display({
        id: COLUMN_ID.lastChecked,
        header: t("credit-registration-sisu-last-checked"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) =>
          original.setup?.check?.checked_at ? (
            <RelativeTime at={original.setup.check.checked_at} absoluteTime={TIME_IN_TITLE} />
          ) : null,
      }),
      columnHelper.display({
        id: COLUMN_ID.details,
        header: t("credit-registration-sisu-column-open"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => (
          <Link href={`#${sisuSetupAnchorId(original.code)}`} appearance={LINK_QUIET}>
            {t("credit-registration-sisu-details")}
          </Link>
        ),
      }),
    ]
  }, [t])
  if (entries.length === 0) {
    return null
  }
  return (
    <Table
      className={tableCss}
      caption={t("credit-registration-sisu-course-codes")}
      columns={columns}
      rows={entries}
      rowKey={(entry) => entry.code}
    />
  )
}

const STATE_RANK: Record<SisuSetupState["kind"], number> = {
  problems: 0,
  could_not_check: 1,
  not_in_sisu: 2,
  not_checked: 3,
  ok: 4,
}

/** The URL fragment, read once the page is in the browser. */
const useHash = (): string => {
  const [hash, setHash] = useState("")
  useEffect(() => {
    setHash(window.location.hash.slice(1))
  }, [])
  return hash
}

/** The check a `#sisu-CODE-check_id` fragment points at. */
const linkedCheckOf = (
  hash: string,
  codes: readonly string[],
): { code: string; checkId: string } | null => {
  for (const code of codes) {
    const prefix = `${sisuSetupAnchorId(code)}-`
    if (hash.startsWith(prefix)) {
      return { code, checkId: hash.slice(prefix.length) }
    }
  }
  return null
}

/** One card per course code, those with problems first; a linked check opens in its card. */
export const SisuCodeCards: React.FC<{
  entries: CourseSisuCode[]
  courseId: string | null | undefined
}> = ({ entries, courseId }) => {
  const checksQuery = useSisuCatalogChecks()
  const hash = useHash()
  const linked = linkedCheckOf(
    hash,
    entries.map((entry) => entry.code),
  )
  const sorted = entries
    .flatMap(({ code, moduleName, setup }) =>
      setup ? [{ code, moduleName, setup, rank: STATE_RANK[codeSetupState(setup).kind] }] : [],
    )
    .toSorted((a, b) => a.rank - b.rank)
  const cardCount = sorted.length
  const hasChecks = checksQuery.data !== undefined
  // The cards render after their data loads, too late for the browser's own jump to the fragment.
  useEffect(() => {
    if (hash && hasChecks && cardCount > 0) {
      document.querySelector(`#${CSS.escape(hash)}`)?.scrollIntoView()
    }
  }, [cardCount, hasChecks, hash])
  return (
    <QueryResult query={checksQuery}>
      {(checks) => (
        <>
          {sorted.map((entry) => (
            <SisuCodeCard
              key={entry.code}
              setup={entry.setup}
              checks={checks}
              moduleName={entry.moduleName}
              courseId={courseId}
              openCheckId={linked?.code === entry.code ? linked.checkId : null}
            />
          ))}
        </>
      )}
    </QueryResult>
  )
}
