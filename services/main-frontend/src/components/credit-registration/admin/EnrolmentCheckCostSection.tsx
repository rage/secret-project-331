"use client"

import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import ScheduledTime from "@/components/credit-registration/ScheduledTime"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type {
  EnrolmentCheckRosterCode,
  SuotarEndpointDailyCost,
  SuotarEndpointRateLimit,
} from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import {
  Badge,
  Disclosure,
  Link,
  RelativeTime,
  SectionCard,
  Table,
} from "@/shared-module/components"
import { formatPercent } from "@/utils/percent"

import {
  ALIGN_END,
  CREDIT_REGISTRATION_NS,
  LINK_QUIET,
  PLAIN_DISCLOSURE,
  TABLE_STACK,
  TIME_DATE,
  TONE,
} from "../constants"
import { codeValueCss, noteCss, stackedCellCss, subheadingCss, subsectionCss } from "../styles"
import { listingErrorLabel, suotarEndpointLabel } from "./adminCreditRegistrationCopy"
import { courseCodeHref } from "./adminLinks"

/** Suotar calls per endpoint per day: the pacing's own cost. */
const DailyCostsTable: React.FC<{ rows: SuotarEndpointDailyCost[] }> = ({ rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-enrolment-check-daily-costs")}
      </h3>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => `${row.endpoint}-${row.day}`}
        rows={rows}
        emptyState={t("credit-registration-admin-no-calls-in-window")}
        columns={[
          {
            id: COLUMN_ID.day,
            header: t("credit-registration-admin-column-day"),
            meta: { minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) => (
              <RelativeTime at={row.day} absoluteTime={TIME_DATE} />
            ),
          },
          {
            id: COLUMN_ID.endpoint,
            header: t("label-endpoint"),
            meta: { minWidth: "12rem" },
            cell: ({ row: { original: row } }) => suotarEndpointLabel(t, row.endpoint),
          },
          {
            id: COLUMN_ID.calls,
            header: t("credit-registration-admin-column-calls"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.call_count,
          },
          {
            id: COLUMN_ID.failedCalls,
            header: t("credit-registration-admin-column-failed-calls"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.failed_call_count,
          },
          {
            id: COLUMN_ID.items,
            header: t("credit-registration-admin-column-items"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.item_count,
          },
          {
            id: COLUMN_ID.maxItemsPerCall,
            header: t("credit-registration-admin-column-max-items-per-call"),
            meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.max_items_per_call,
          },
          {
            id: COLUMN_ID.creditRegistrationP50Ms,
            header: t("label-credit-registration-p50-ms"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.p50_duration_ms ?? <AbsentValue />,
          },
          {
            id: COLUMN_ID.creditRegistrationP95Ms,
            header: t("label-credit-registration-p95-ms"),
            meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.p95_duration_ms ?? <AbsentValue />,
          },
        ]}
      />
    </div>
  )
}

const byFailuresThenCode = (a: EnrolmentCheckRosterCode, b: EnrolmentCheckRosterCode): number =>
  b.consecutive_failures - a.consecutive_failures || a.course_code.localeCompare(b.course_code)

/** A code someone waits on or whose fetch fails; the rest run on the plain weekly schedule. */
const isWorthALook = (row: EnrolmentCheckRosterCode): boolean =>
  row.waiting_count > 0 || row.consecutive_failures > 0

const FailuresCell: React.FC<{ row: EnrolmentCheckRosterCode }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (row.consecutive_failures === 0) {
    return null
  }
  return (
    <span className={stackedCellCss}>
      <Badge tone={TONE.DANGER} size="compact">
        {row.consecutive_failures}
      </Badge>
      {row.last_error && <span className={noteCss}>{listingErrorLabel(t, row.last_error)}</span>}
      {row.retry_not_before && (
        <span className={noteCss}>
          {t("credit-registration-admin-enrolment-checks-backoff-note")}{" "}
          <ScheduledTime at={row.retry_not_before} />
        </span>
      )}
    </span>
  )
}

const RosterCodesTable: React.FC<{ rows: EnrolmentCheckRosterCode[]; labelledBy: string }> = ({
  rows,
  labelledBy,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const failuresColumn: TableColumnDef<EnrolmentCheckRosterCode>[] = rows.some(
    (row) => row.consecutive_failures > 0,
  )
    ? [
        {
          id: COLUMN_ID.failures,
          header: t("credit-registration-admin-column-failures"),
          meta: { align: ALIGN_END, minWidth: "10rem" },
          cell: ({ row: { original: row } }) => <FailuresCell row={row} />,
        },
      ]
    : []
  return (
    <Table
      labelledBy={labelledBy}
      responsive={TABLE_STACK}
      rowKey={(row) => row.course_code}
      rows={rows}
      emptyState={t("credit-registration-admin-no-roster-codes")}
      columns={[
        {
          id: COLUMN_ID.courseCode,
          header: t("credit-registration-admin-column-course-code"),
          meta: { minWidth: "10rem" },
          cell: ({ row: { original: row } }) => (
            <span className={stackedCellCss}>
              <Link href={courseCodeHref(row.course_code)} appearance={LINK_QUIET}>
                <code className={codeValueCss}>{row.course_code}</code>
              </Link>
              <span className={noteCss}>
                {t("credit-registration-admin-enrolment-checks-modules-count", {
                  count: row.module_count,
                })}
              </span>
            </span>
          ),
        },
        {
          id: COLUMN_ID.speedingUpFetches,
          header: t("credit-registration-admin-column-speeding-up-fetches"),
          meta: { align: ALIGN_END, minWidth: "8rem" },
          cell: ({ row: { original: row } }) => row.waiting_count,
        },
        {
          id: COLUMN_ID.lastFetched,
          header: t("credit-registration-admin-column-last-fetched"),
          meta: { minWidth: "10rem" },
          cell: ({ row: { original: row } }) => (
            <span className={stackedCellCss}>
              <ZonedTimestamp at={row.last_fetched_at} />
              {row.is_fetched_alone && (
                <span className={noteCss}>
                  {t("credit-registration-admin-enrolment-checks-fetched-alone")}
                </span>
              )}
              {row.last_fetch_duration_ms !== null && row.last_fetch_duration_ms !== undefined && (
                <span className={noteCss}>
                  {t("credit-registration-admin-enrolment-checks-fetch-note", {
                    duration: row.last_fetch_duration_ms,
                    count: row.last_listed_person_count ?? 0,
                  })}
                </span>
              )}
            </span>
          ),
        },
        {
          id: COLUMN_ID.nextFetch,
          header: t("credit-registration-admin-column-next-fetch"),
          meta: { minWidth: "8rem" },
          cell: ({ row: { original: row } }) => <ScheduledTime at={row.next_fetch_at} />,
        },
        ...failuresColumn,
      ]}
    />
  )
}

/** Every course code's own listing schedule; the codes nobody waits on and that fetch fine collapsed. */
const RosterCodesBlock: React.FC<{ rows: EnrolmentCheckRosterCode[] }> = ({ rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const othersHeadingId = useId()
  const sorted = rows.toSorted(byFailuresThenCode)
  const active = sorted.filter((row) => isWorthALook(row))
  const others = sorted.filter((row) => !isWorthALook(row))

  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-enrolment-check-roster-codes")}
      </h3>
      {(active.length > 0 || others.length === 0) && (
        <RosterCodesTable rows={active} labelledBy={headingId} />
      )}
      {others.length > 0 && (
        <Disclosure
          title={
            <span id={othersHeadingId}>
              {t("credit-registration-admin-other-course-codes", { count: others.length })}
            </span>
          }
          variant={PLAIN_DISCLOSURE}
        >
          <RosterCodesTable rows={others} labelledBy={othersHeadingId} />
        </Disclosure>
      )}
    </div>
  )
}

/** The limiter state the live worker last reported, per endpoint. */
const RateLimitsTable: React.FC<{ rows: SuotarEndpointRateLimit[] }> = ({ rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-enrolment-check-rate-limits")}
      </h3>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => row.endpoint}
        rows={rows}
        emptyState={t("credit-registration-admin-enrolment-checks-rate-limits-empty")}
        columns={[
          {
            id: COLUMN_ID.endpoint,
            header: t("label-endpoint"),
            meta: { minWidth: "12rem" },
            cell: ({ row: { original: row } }) => suotarEndpointLabel(t, row.endpoint),
          },
          {
            id: COLUMN_ID.rateShare,
            header: t("credit-registration-admin-column-rate-share"),
            meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
            cell: ({ row: { original: row } }) => formatPercent(row.rate_share * 100),
          },
          {
            id: COLUMN_ID.fullRate,
            header: t("credit-registration-admin-column-full-rate"),
            meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.full_rate_per_minute,
          },
          {
            id: COLUMN_ID.available,
            header: t("credit-registration-admin-column-available"),
            meta: { align: ALIGN_END, minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) => row.available,
          },
          {
            id: COLUMN_ID.recordedAt,
            header: t("credit-registration-admin-column-recorded-at"),
            meta: { minWidth: "8rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.updated_at} />,
          },
        ]}
      />
    </div>
  )
}

/** What the pacing costs Suotar: calls by day, each course code's listing schedule, and the limiter. */
const EnrolmentCheckCostSection: React.FC<{
  dailyCosts: SuotarEndpointDailyCost[]
  rosterCodes: EnrolmentCheckRosterCode[]
  rateLimits: SuotarEndpointRateLimit[]
}> = ({ dailyCosts, rosterCodes, rateLimits }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  return (
    <SectionCard title={t("credit-registration-heading-enrolment-check-cost")} titleId={headingId}>
      <DailyCostsTable rows={dailyCosts} />
      <RosterCodesBlock rows={rosterCodes} />
      <RateLimitsTable rows={rateLimits} />
    </SectionCard>
  )
}

export default EnrolmentCheckCostSection
