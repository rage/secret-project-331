"use client"

import { css } from "@emotion/css"
import { today as todayIn } from "@internationalized/date"
import React, { useId, useMemo } from "react"
import { useTranslation } from "react-i18next"

import type {
  CreditRegistrationCourseStats,
  SisuCaller,
  SisuCatalogSystem,
  SisuCheckDefinition,
} from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import {
  Badge,
  createTableColumnHelper,
  Link,
  QueryResults,
  RelativeTime,
  SectionCard,
  StatusText,
  Table,
  metaCss,
} from "@/shared-module/components"

import { useCreditRegistrationCourseStats } from "../admin/adminCreditRegistrationHooks"
import { COLUMN_ID } from "../columnIds"
import {
  ALIGN_END,
  BADGE_COMPACT,
  CREDIT_REGISTRATION_NS,
  LINK_QUIET,
  TIME_DATE,
  TONE,
} from "../constants"
import { sectionCardsCss } from "../styles"
import { ChecksTable, type ChecksTableRow } from "./ChecksTable"
import CountText from "./CountText"
import { affectsColumn } from "./sisuColumns"
import { SISU_CALLERS, STATUS_PROBLEM } from "./sisuDisplay"
import { useSisuCatalogChecks, useSisuCatalogSystem } from "./sisuHooks"
import { CHECK_STATUS_ORDER, checkStatusOf } from "./sisuStatus"
import { secondaryCss } from "./sisuStyles"
import SisuSubsection from "./SisuSubsection"
import { courseSisuSetupHref, coursesWithSisuProblemsHref } from "./sisuUrls"

/** How many days of calls the Sisu calls card shows. */
const CALL_DAYS = 7

/** Where the backend's call days turn. */
const SISU_TIME_ZONE = "Europe/Helsinki"

/** Today as the call days are written, `YYYY-MM-DD`. */
const todayInHelsinki = (): string => todayIn(SISU_TIME_ZONE).toString()

const bodyCss = css`
  display: grid;
  gap: var(--space-4);
  min-width: 0;
`

const leadCss = css`
  margin: 0;
  max-width: 72ch;
`

const strongCss = css`
  font-weight: 600;
`

const dayCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2) var(--space-3);
`

const coursesCss = css`
  margin: 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: var(--space-2);
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-3);
  }
`

/** One Helsinki day's calls, per caller. */
interface DayCalls {
  day: string
  calls: Record<SisuCaller, { calls: number; failed: number }>
}

const emptyCalls = (): DayCalls["calls"] =>
  Object.fromEntries(
    SISU_CALLERS.map((caller) => [caller, { calls: 0, failed: 0 }]),
  ) as DayCalls["calls"]

const callsByDay = (system: SisuCatalogSystem): DayCalls[] => {
  const today = todayInHelsinki()
  const days = new Map<string, DayCalls>([[today, { day: today, calls: emptyCalls() }]])
  for (const row of system.daily_calls) {
    const entry = days.get(row.day) ?? { day: row.day, calls: emptyCalls() }
    entry.calls[row.caller] = { calls: row.call_count, failed: row.failed_count }
    days.set(row.day, entry)
  }
  return [...days.values()].toSorted((a, b) => b.day.localeCompare(a.day))
}

const SisuCallsCard: React.FC<{ system: SisuCatalogSystem }> = ({ system }) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const today = todayInHelsinki()
  const rows = useMemo(() => callsByDay(system), [system])
  const number = (value: number) => value.toLocaleString(i18n.language)
  const documentTotal = system.documents_reused + system.documents_fetched

  const columns = useMemo<TableColumnDef<DayCalls>[]>(() => {
    const columnHelper = createTableColumnHelper<DayCalls>()
    const callerHeaders: Record<SisuCaller, string> = {
      background: t("credit-registration-sisu-caller-background"),
      course_descriptions: t("credit-registration-sisu-caller-course-descriptions"),
      chatbot: t("credit-registration-sisu-caller-chatbot"),
    }
    return [
      columnHelper.display({
        id: COLUMN_ID.day,
        header: t("credit-registration-sisu-column-day"),
        meta: { isRowHeader: true, nowrap: true },
        cell: ({ row: { original } }) => (
          <span className={dayCss}>
            {original.day}
            {original.day === today && (
              <span className={metaCss}>{t("credit-registration-sisu-today")}</span>
            )}
            {original.calls.background.calls >= system.daily_background_cap && (
              <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
                {t("credit-registration-sisu-limit-reached")}
              </Badge>
            )}
          </span>
        ),
      }),
      ...SISU_CALLERS.map((caller) =>
        columnHelper.group({
          id: caller,
          header: callerHeaders[caller],
          columns: [
            columnHelper.display({
              id: `${caller}-calls`,
              header: t("credit-registration-sisu-column-calls"),
              meta: { align: ALIGN_END },
              cell: ({ row: { original } }) => <CountText count={original.calls[caller].calls} />,
            }),
            columnHelper.display({
              id: `${caller}-failed`,
              header: t("credit-registration-sisu-column-failed"),
              meta: { align: ALIGN_END },
              cell: ({ row: { original } }) => (
                <CountText count={original.calls[caller].failed} isException />
              ),
            }),
          ],
        }),
      ),
    ]
  }, [system.daily_background_cap, t, today])

  return (
    <SectionCard
      title={t("credit-registration-sisu-calls-heading")}
      titleId={headingId}
      titleAside={
        system.is_disabled ? (
          <StatusText tone={STATUS_PROBLEM}>{t("credit-registration-sisu-calls-off")}</StatusText>
        ) : (
          <StatusText>{t("credit-registration-sisu-calls-on")}</StatusText>
        )
      }
      meta={t("credit-registration-sisu-calls-limit", {
        cap: number(system.daily_background_cap),
      })}
    >
      <div className={bodyCss}>
        <p className={leadCss}>
          {t("credit-registration-sisu-calls-used-today", {
            used: number(system.background_calls_today),
            cap: number(system.daily_background_cap),
          })}
          {documentTotal > 0 &&
            ` ${t("credit-registration-sisu-documents-reused", {
              reused: number(system.documents_reused),
              fetched: number(system.documents_fetched),
              percent: Math.round((system.documents_reused / documentTotal) * 100),
            })}`}
        </p>
        <SisuSubsection
          heading={t("credit-registration-sisu-calls-per-day")}
          caption={t("credit-registration-sisu-last-days", { count: CALL_DAYS })}
        >
          {(callsHeadingId) => (
            <Table
              labelledBy={callsHeadingId}
              columns={columns}
              rows={rows}
              rowKey={(row) => row.day}
            />
          )}
        </SisuSubsection>
      </div>
    </SectionCard>
  )
}

/** A check's row on the System tab, counted over every course code. */
interface SystemCheckRow extends ChecksTableRow {
  openCodeCount: number
  everCodeCount: number
}

/** A course code where a confirmed check has an open finding, for the check's detail. */
interface AffectedCourse {
  unit: CreditRegistrationCourseStats
  code: string
  since: string
}

const AffectedCourses: React.FC<{ courses: AffectedCourse[] }> = ({ courses }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (courses.length === 0) {
    return null
  }
  return (
    <ul className={coursesCss} aria-label={t("credit-registration-sisu-courses-affected")}>
      {courses.map(({ unit, code, since }) => (
        <li key={unit.credit_unit_id}>
          <span className={strongCss}>{code}</span>
          <span>{unit.course_name}</span>
          {unit.course_module_name && (
            <span className={secondaryCss}>{unit.course_module_name}</span>
          )}
          <span className={secondaryCss}>
            {t("credit-registration-sisu-since")}{" "}
            <RelativeTime at={since} absoluteTime={TIME_DATE} />
          </span>
          <Link
            href={courseSisuSetupHref(unit.course_or_target_id, code)}
            appearance={LINK_QUIET}
            prefetch={false}
          >
            {t("credit-registration-sisu-checks-heading")}
          </Link>
        </li>
      ))}
    </ul>
  )
}

const SisuChecksCard: React.FC<{
  system: SisuCatalogSystem
  checks: SisuCheckDefinition[]
  units: CreditRegistrationCourseStats[]
}> = ({ system, checks, units }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const codeCount =
    system.checked_code_count +
    system.not_in_sisu_code_count +
    system.could_not_check_code_count +
    system.never_checked_code_count
  // A code that could not be checked may still hold findings from an earlier check.
  const hasCheckResults = system.checked_code_count + system.could_not_check_code_count > 0

  const rows = useMemo<SystemCheckRow[]>(() => {
    const counts = new Map(system.check_counts.map((count) => [count.check_id, count]))
    return checks
      .map((check) => {
        const count = counts.get(check.check_id)
        const openCodeCount = count?.open_code_count ?? 0
        const status = checkStatusOf(check.spec, openCodeCount > 0)
        const affected: AffectedCourse[] =
          status === "problem"
            ? units.flatMap((unit) => {
                const problem = unit.sisu_setup_problems.find((p) => p.check_id === check.check_id)
                return problem && unit.uh_course_code
                  ? [{ unit, code: unit.uh_course_code, since: problem.first_seen_at }]
                  : []
              })
            : []
        return {
          checkId: check.check_id,
          spec: check.spec,
          status,
          openCodeCount,
          everCodeCount: count?.ever_code_count ?? 0,
          detail: <AffectedCourses courses={affected} />,
        }
      })
      .toSorted(
        (a, b) =>
          CHECK_STATUS_ORDER.indexOf(a.status) - CHECK_STATUS_ORDER.indexOf(b.status) ||
          b.openCodeCount - a.openCodeCount ||
          b.everCodeCount - a.everCodeCount,
      )
  }, [checks, system.check_counts, units])

  const columns = useMemo<TableColumnDef<SystemCheckRow>[]>(() => {
    const columnHelper = createTableColumnHelper<SystemCheckRow>()
    return [
      columnHelper.display({
        id: COLUMN_ID.coursesAffected,
        header: t("credit-registration-sisu-column-courses-affected"),
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) =>
          original.openCodeCount > 0 ? (
            <CountText count={original.openCodeCount} isException={original.status === "problem"} />
          ) : null,
      }),
      affectsColumn<SystemCheckRow>(t),
      columnHelper.display({
        id: COLUMN_ID.ever,
        header: t("credit-registration-sisu-column-ever"),
        meta: { align: ALIGN_END, nowrap: true },
        cell: ({ row: { original } }) => <CountText count={original.everCodeCount} />,
      }),
    ]
  }, [t])

  return (
    <SectionCard
      title={t("credit-registration-sisu-checks-card-heading")}
      titleId={headingId}
      titleAside={
        <span className={metaCss}>
          {t("credit-registration-sisu-course-code-count", { count: codeCount })}
        </span>
      }
      actions={
        <Link href={coursesWithSisuProblemsHref()} prefetch={false}>
          {t("credit-registration-sisu-courses-with-problems")}
        </Link>
      }
    >
      <div className={bodyCss}>
        <p className={leadCss}>
          {t("credit-registration-sisu-code-outcomes", {
            checked: system.checked_code_count,
            notInSisu: system.not_in_sisu_code_count,
            couldNotCheck: system.could_not_check_code_count,
            neverChecked: system.never_checked_code_count,
          })}
        </p>
        {/* Until some code has been checked there are no findings, and every check would read as passed. */}
        {hasCheckResults && (
          <ChecksTable
            rows={rows}
            columns={columns}
            caption={t("credit-registration-sisu-checks-system-caption")}
            headingAside={
              <span className={metaCss}>{t("credit-registration-sisu-counted-in-codes")}</span>
            }
          />
        )}
      </div>
    </SectionCard>
  )
}

/** The System tab's Sisu cards: the calls to Sisu and how often each setup check finds something. */
const SisuSystemSections: React.FC = () => {
  const systemQuery = useSisuCatalogSystem(CALL_DAYS)
  const checksQuery = useSisuCatalogChecks()
  const statsQuery = useCreditRegistrationCourseStats()
  return (
    <QueryResults
      queries={[systemQuery, checksQuery, statsQuery] as const}
      treatEmptyAsData
      contentClassName={sectionCardsCss}
      renderData={([system, checks, stats]) => (
        <>
          <SisuCallsCard system={system} />
          <SisuChecksCard system={system} checks={checks} units={stats.credit_units} />
        </>
      )}
    />
  )
}

export default SisuSystemSections
