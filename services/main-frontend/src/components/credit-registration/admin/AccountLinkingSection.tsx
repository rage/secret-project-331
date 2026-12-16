"use client"

import { css, cx } from "@emotion/css"
import { useQueryClient } from "@tanstack/react-query"
import { ArrowRight } from "@vectopus/atlas-icons-react"
import React, { useId, useState } from "react"
import { Trans, useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { EmailAddress } from "@/components/credit-registration/EmailAddress"
import InlineParts from "@/components/credit-registration/InlineParts"
import ScheduledTime from "@/components/credit-registration/ScheduledTime"
import {
  formatZonedTimestamp,
  ZonedTimestamp,
} from "@/components/credit-registration/ZonedTimestamp"
import { getAccountLinkingStatsQueryKey } from "@/generated/api/@tanstack/react-query.generated"
import {
  adminDismissStudyRegistryConflict,
  adminUnlinkStudentNumber,
} from "@/generated/api/sdk.generated"
import type {
  AccountLinkingCourseCode,
  AccountLinkingPresser,
  AccountLinkingStaleAddress,
  AccountLinkingStats,
  CreditRegistrationAttentionReason,
  StudentNumberVerificationMethod,
  StudyRegistryStudentNumberConflict,
  TimelinePhase,
  TimelineStep,
} from "@/generated/api/types.generated"
import usePaginationInfo from "@/shared-module/common/hooks/usePaginationInfo"
import {
  creditRegistrationItemRoute,
  creditRegistrationLinkingEmailsRoute,
} from "@/shared-module/common/utils/routes"
import type {
  MenuItemDescriptor,
  StatTileDeltaTone,
  TableColumnDef,
} from "@/shared-module/components"
import {
  Badge,
  FilterChipGroup,
  Disclosure,
  Infobox,
  Link,
  Menu,
  Pagination,
  QueryResult,
  SectionCard,
  StatTile,
  StatTileList,
  Table,
} from "@/shared-module/components"

import {
  ADMIN_PAGE_SIZE_OPTIONS,
  ALIGN_END,
  BADGE_COMPACT,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  PLAIN_DISCLOSURE,
  QUIET_REFRESH,
  SEND_FAILED,
  SINGLE_SELECTION,
  TABLE_STACK,
  TONE,
} from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import {
  breakAnywhereCss,
  codeValueCss,
  noteCss,
  proseCss,
  rowCss,
  sectionCardsCss,
  sectionCss,
  spacedRowCss,
  stackedCellCss,
  subheadingCss,
  subsectionCss,
} from "../styles"
import {
  attentionReasonLabel,
  enrolmentRouteLabel,
  listingErrorLabel,
  sendStatusLabel,
  verificationMethodLabel,
} from "./adminCreditRegistrationCopy"
import {
  LINKING_STATS_WINDOW_DAYS,
  useAccountLinkingStats,
  useAdminVerifiedStudentNumbers,
  useInvalidateAfterLinkingChange,
} from "./adminCreditRegistrationHooks"
import AdminLinkingCandidatesButton from "./AdminLinkingCandidatesButton"
import {
  attentionPhaseAnchorId,
  courseCodeAnchorId,
  needsAttentionHref,
  phaseHref,
} from "./adminLinks"
import AdminManualLinkButton from "./AdminManualLinkButton"
import AdminManualLinkDialog from "./AdminManualLinkDialog"
import AdminResendLinkingEmailDialog from "./AdminResendLinkingEmailDialog"
import AdminSendLinkingEmailButton from "./AdminSendLinkingEmailButton"
import { AUDIT_ACTION } from "./auditActions"
import FetchEnrolmentListNowButton from "./FetchEnrolmentListNowButton"
import LinkingEmailSendStatus from "./LinkingEmailSendStatus"
import { moduleSubtitleParts } from "./moduleSubtitle"
import { isUnhealthyPhase, phaseHealth, phaseHealthLabel } from "./phaseStatus"
import { registrationsListHref } from "./registrationsListUrl"
import StudentCell, { STUDENT_COLUMN_MIN_WIDTH } from "./StudentCell"
import { ENGAGEMENTS, engagementLabel } from "./timelineSteps"
import { useHashTarget, useOpenedByLink } from "./useHashTarget"
import { useReasonConfirmAction } from "./useReasonConfirmAction"

const CLAIMS_PER_PAGE = 25
const DAY_SECS = 86_400
const ARROW_SIZE = 14

const RESEND_ITEM = "resend"
const LINK_BY_HAND_ITEM = "link-by-hand"

/** The two ways a link is made one by one; the study registry import is reported as a total. */
const RECENT_LINK_METHODS = [
  "emailed_link",
  "admin_manual",
] as const satisfies readonly StudentNumberVerificationMethod[]
const STUDY_REGISTRY: StudentNumberVerificationMethod = "study_registry"
const ADMIN_MANUAL: StudentNumberVerificationMethod = "admin_manual"

const STUCK_DELTA_TONE: StatTileDeltaTone = "negative"
const WAITING_FOR_STUDENT_NUMBER: TimelineStep = "waiting_for_student_number"
const WAITING_FOR_STUDENT_NUMBER_PHASE: TimelinePhase = "student_number"
const STUDENT_NUMBER_STUCK: CreditRegistrationAttentionReason = "student_number_stuck"

/** Capped, so the count does not sit a screen away from the domain it belongs to. */
const narrowTableCss = css`
  max-width: 24rem;
`

const addressListCss = css`
  display: grid;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
`

/** Inline, so a label that wraps keeps the arrow after its last word. */
const arrowLinkCss = css`
  svg {
    margin-left: var(--space-2);
    vertical-align: middle;
  }
`

const findingListCss = css`
  display: grid;
  margin: 0;
  padding-left: var(--space-4);
  list-style: none;
`

const healthListCss = css`
  display: grid;
  gap: var(--space-2);
  margin: 0;
  padding-left: var(--space-5);
`

/** A count, or null at zero or when unknown: for leaving out list items and notes that would say none. */
const nonZero = (count: number | null | undefined): number | null =>
  count === null || count === undefined || count === 0 ? null : count

/** What stops linking emails going out, when anything does; nothing when all is well. */
const HealthBanner: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const stoppedPhases = stats.processing_phases.filter((phase) => {
    const health = phaseHealth(phase)
    return health === "paused" || isUnhealthyPhase(health)
  })
  const failingCodes = stats.course_codes.filter(
    (code) => code.is_fetch_failing && code.pressed_waiting_count > 0,
  )
  if (stats.account_linking_enabled && stoppedPhases.length === 0 && failingCodes.length === 0) {
    return null
  }
  return (
    <Infobox tone={TONE.WARNING}>
      <ul className={healthListCss}>
        {!stats.account_linking_enabled && (
          <li>{t("credit-registration-admin-account-linking-disabled")}</li>
        )}
        {stoppedPhases.map((phase) => (
          <li key={phase.phase}>
            {phase.paused_at
              ? t("credit-registration-admin-linking-health-phase-paused", {
                  phase: phase.phase,
                  time: formatZonedTimestamp(new Date(phase.paused_at)),
                })
              : t("credit-registration-admin-linking-health-phase-unhealthy", {
                  phase: phase.phase,
                  health: phaseHealthLabel(t, phaseHealth(phase)),
                })}{" "}
            {phase.pause_reason && `${phase.pause_reason} `}
            <Link href={phaseHref(phase.phase)}>
              {t("credit-registration-admin-problem-see-phase")}
            </Link>
          </li>
        ))}
        {failingCodes.map((code) => (
          <li key={code.course_code}>
            {t("credit-registration-admin-linking-health-code-failing", {
              code: code.course_code,
              count: code.pressed_waiting_count,
            })}{" "}
            <Link href={`#${courseCodeAnchorId(code.course_code)}`}>
              {t("credit-registration-admin-problem-see-course-code")}
            </Link>
          </li>
        ))}
      </ul>
    </Infobox>
  )
}

/** Where a presser's linking email stands, from what is known about their course code. */
const presserStatus = (t: CreditRegistrationTFunction, row: AccountLinkingPresser): string => {
  if (row.is_stuck) {
    return attentionReasonLabel(t, STUDENT_NUMBER_STUCK)
  }
  if (row.is_fetch_failing) {
    return t("credit-registration-admin-presser-fetch-failing")
  }
  if (row.is_enrolment_list_empty) {
    return t("credit-registration-admin-status-enrolment-list-empty")
  }
  if (row.linking_emails_on_code_since_press > 0) {
    return t("credit-registration-admin-status-linking-email-went-out")
  }
  return row.next_fetch_at
    ? t("credit-registration-admin-presser-next-fetch", {
        time: formatZonedTimestamp(new Date(row.next_fetch_at)),
      })
    : t("credit-registration-admin-status-waiting-for-linking-email")
}

/** Whether a fetch that could send linking emails has started since the press. */
const isFetchedSincePress = (row: AccountLinkingPresser): boolean =>
  row.last_mailing_fetch_started_at !== null &&
  row.last_mailing_fetch_started_at !== undefined &&
  new Date(row.last_mailing_fetch_started_at) >= new Date(row.pressed_at)

const PresserStatusCell: React.FC<{ row: AccountLinkingPresser }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <span className={stackedCellCss}>
      <span>{presserStatus(t, row)}</span>
      {row.is_stuck && (
        <Link
          href={needsAttentionHref(attentionPhaseAnchorId(WAITING_FOR_STUDENT_NUMBER_PHASE))}
          prefetch={false}
          className={arrowLinkCss}
        >
          {t("credit-registration-admin-handled-in-needs-attention")}
          <ArrowRight size={ARROW_SIZE} aria-hidden />
        </Link>
      )}
    </span>
  )
}

/**
 * A stuck presser gets the guess while account linking is on; anyone else a fetch, until one that
 * could email them has run since the press.
 */
const PresserAction: React.FC<{ row: AccountLinkingPresser; isLinkingEnabled: boolean }> = ({
  row,
  isLinkingEnabled,
}) => {
  if (row.is_stuck && isLinkingEnabled) {
    return (
      <AdminLinkingCandidatesButton
        registrationId={row.credit_registration_id}
        variant={BUTTON_SECONDARY}
      />
    )
  }
  if (row.uh_course_code && !isFetchedSincePress(row)) {
    return <FetchEnrolmentListNowButton courseCode={row.uh_course_code} />
  }
  return null
}

/** Students who pressed "I have enrolled" and still have no linked student number, stuck first. */
const PressersSection: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <SectionCard title={t("credit-registration-heading-pressers")} titleId={headingId}>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => row.credit_registration_id}
        rows={stats.pressers}
        emptyState={t("credit-registration-admin-no-pressers")}
        columns={[
          {
            id: COLUMN_ID.student,
            header: t("label-student"),
            meta: { minWidth: STUDENT_COLUMN_MIN_WIDTH },
            cell: ({ row: { original: row } }) => (
              <StudentCell
                row={row}
                href={creditRegistrationItemRoute(row.credit_registration_id)}
              />
            ),
          },
          {
            id: COLUMN_ID.course,
            header: t("label-course"),
            meta: { grow: true, minWidth: "9rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <span className={breakAnywhereCss}>{row.course_name}</span>
                <InlineParts
                  className={noteCss}
                  parts={moduleSubtitleParts(row.course_module_name, row.uh_course_code)}
                />
              </span>
            ),
          },
          {
            id: COLUMN_ID.creditRegistrationPressed,
            header: t("label-credit-registration-pressed"),
            meta: { minWidth: "7rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <ZonedTimestamp at={row.pressed_at} />
                <span className={noteCss}>{enrolmentRouteLabel(t, row.enrolment_route)}</span>
              </span>
            ),
          },
          {
            id: COLUMN_ID.enrolmentList,
            header: t("credit-registration-admin-column-enrolment-list"),
            meta: { minWidth: "9rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <span>
                  {t("credit-registration-admin-fetch-last")}{" "}
                  <ZonedTimestamp at={row.last_fetched_at} />
                </span>
                <span className={noteCss}>
                  {t("credit-registration-admin-fetch-next")}{" "}
                  <ScheduledTime at={row.next_fetch_at} />
                </span>
              </span>
            ),
          },
          {
            id: COLUMN_ID.status,
            header: t("label-status"),
            meta: { grow: 2, minWidth: "10rem" },
            cell: ({ row: { original: row } }) => <PresserStatusCell row={row} />,
          },
          {
            id: COLUMN_ID.actions,
            header: t("label-actions"),
            meta: { minWidth: "6rem" },
            cell: ({ row: { original: row } }) => (
              <PresserAction row={row} isLinkingEnabled={stats.account_linking_enabled} />
            ),
          },
        ]}
      />
    </SectionCard>
  )
}

/** Students waiting for a student number since the cutoff, by what they have done. */
const WaitingCounts: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const counts = stats.engagement_counts
  return (
    <StatTileList ariaLabel={t("credit-registration-heading-waiting-for-student-number")}>
      {ENGAGEMENTS.map((engagement) => (
        <StatTile
          key={engagement}
          label={engagementLabel(t, engagement)}
          value={counts[engagement]}
          href={registrationsListHref({
            steps: [WAITING_FOR_STUDENT_NUMBER],
            engagements: [engagement],
          })}
          {...(engagement === "pressed" && counts.pressed_stuck > 0
            ? {
                delta:
                  counts.pressed_stuck === counts.pressed
                    ? t("credit-registration-admin-all-stuck")
                    : t("credit-registration-admin-stuck-of-them", { count: counts.pressed_stuck }),
                deltaTone: STUCK_DELTA_TONE,
              }
            : {})}
        />
      ))}
    </StatTileList>
  )
}

/** Links that went out and can still be used, oldest first. */
const UnusedLinksBlock: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  if (stats.unused_links.length === 0) {
    return null
  }
  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-unused-links")}
      </h3>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => row.id}
        rows={stats.unused_links}
        columns={[
          {
            id: COLUMN_ID.course,
            header: t("label-course"),
            meta: { grow: true, minWidth: "12rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <span className={breakAnywhereCss}>{row.course_name}</span>
                {row.uh_course_code && (
                  <code className={cx(noteCss, codeValueCss)}>{row.uh_course_code}</code>
                )}
              </span>
            ),
          },
          {
            id: COLUMN_ID.sentTo,
            header: t("credit-registration-admin-column-sent-to"),
            meta: { minWidth: "12rem" },
            cell: ({ row: { original: row } }) => <EmailAddress address={row.emailed_to} />,
          },
          {
            id: COLUMN_ID.linkAge,
            header: t("credit-registration-admin-column-link-age"),
            meta: { minWidth: "7rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.claimed_at} />,
          },
          {
            id: COLUMN_ID.linkExpires,
            header: t("credit-registration-admin-column-link-expires"),
            meta: { minWidth: "8rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ScheduledTime at={row.expires_at} />,
          },
        ]}
      />
      <div className={rowCss}>
        <Link href={creditRegistrationLinkingEmailsRoute()} prefetch={false}>
          {t("credit-registration-admin-show-all-unused-links")}
        </Link>
      </div>
    </div>
  )
}

/** Recipient domains our sender could not reach at all. */
const FailureDomainsBlock: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  if (stats.hard_failure_domains.length === 0) {
    return null
  }
  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-failure-domains")}
      </h3>
      <Table
        className={narrowTableCss}
        labelledBy={headingId}
        rowKey={(row) => row.domain}
        rows={stats.hard_failure_domains}
        columns={[
          {
            id: COLUMN_ID.domain,
            header: t("label-domain"),
            meta: { grow: true },
            cell: ({ row: { original: row } }) => (
              <code className={codeValueCss}>{row.domain}</code>
            ),
          },
          {
            id: COLUMN_ID.count,
            header: t("label-count"),
            meta: { align: ALIGN_END, nowrap: true },
            cell: ({ row: { original: row } }) => row.count,
          },
        ]}
      />
    </div>
  )
}

/** The window's linking emails in a few numbers, with the lists behind them collapsed. */
const LinkingEmailsSection: React.FC<{ stats: AccountLinkingStats; windowDays: number }> = ({
  stats,
  windowDays,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const totals = stats.send_status_totals
  const notSentYet =
    totals.waiting_for_link_emails + totals.waiting_for_email_worker + totals.retrying
  return (
    <SectionCard
      title={t("credit-registration-heading-linking-emails")}
      titleId={headingId}
      meta={t("credit-registration-heading-linking-window", { days: windowDays })}
    >
      <StatTileList ariaLabel={t("credit-registration-heading-linking-emails")} size="compact">
        <StatTile label={t("credit-registration-admin-send-status-sent")} value={totals.sent} />
        <StatTile label={t("credit-registration-admin-links-used")} value={totals.used} />
        <StatTile
          label={t("credit-registration-admin-send-status-send-failed")}
          value={totals.send_failed}
          alertWhenNonZero
        />
        {notSentYet > 0 && (
          <StatTile
            label={t("credit-registration-admin-linking-emails-not-sent-yet")}
            value={notSentYet}
          />
        )}
      </StatTileList>
      <UnusedLinksBlock stats={stats} />
      <FailureDomainsBlock stats={stats} />
      {stats.stale_addresses.length > 0 && <StaleAddressBlock stats={stats} />}
      <RecentLinkingEmailsBlock stats={stats} />
    </SectionCard>
  )
}

/**
 * What happened to each person on a code's last list that fed linking; zeros left out. Unused links
 * are only a note: they may come from earlier lists.
 */
const CourseCodeFindings: React.FC<{ row: AccountLinkingCourseCode }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const counters = row.linking
  const outcomes = [
    { label: t("credit-registration-admin-found-mailed"), value: counters?.mailed_count },
    {
      label: t("credit-registration-admin-found-already-linked"),
      value: counters?.already_linked_count,
    },
    {
      label: t("credit-registration-admin-found-earlier-link-works"),
      value: counters?.suppressed_by_dedup_count,
    },
    {
      label: t("credit-registration-admin-found-sending-limit"),
      value: counters?.suppressed_by_rate_cap_count,
    },
    { label: t("credit-registration-admin-found-no-address"), value: counters?.no_address_count },
  ].filter((outcome) => nonZero(outcome.value) !== null)
  const earlyEnrolees = nonZero(row.unlinked_enrolled_before_count)
  const unusedLinks = nonZero(row.unused_link_count)
  const unusedLinksNote = unusedLinks !== null && (
    <span className={noteCss}>
      {t("credit-registration-admin-unused-links-on-code", { count: unusedLinks })}
    </span>
  )
  if (!counters) {
    return unusedLinksNote ? (
      <span className={stackedCellCss}>
        <AbsentValue />
        {unusedLinksNote}
      </span>
    ) : (
      <AbsentValue />
    )
  }
  return (
    <span className={stackedCellCss}>
      <span>
        {t("credit-registration-admin-found-enrolled-since", {
          count: counters.listed_person_count,
        })}
      </span>
      {outcomes.length > 0 && (
        // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- list-style: none makes VoiceOver drop the implicit list role
        <ul className={findingListCss} role="list">
          {outcomes.map((outcome) => (
            <li key={outcome.label}>
              {outcome.label}: {outcome.value}
            </li>
          ))}
        </ul>
      )}
      {earlyEnrolees !== null && (
        <span>
          {t("credit-registration-admin-found-enrolled-before", { count: earlyEnrolees })}
        </span>
      )}
      {unusedLinksNote}
    </span>
  )
}

const CourseCodeCell: React.FC<{ row: AccountLinkingCourseCode }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <span id={courseCodeAnchorId(row.course_code)} className={cx(stackedCellCss, breakAnywhereCss)}>
      <code className={codeValueCss}>{row.course_code}</code>
      {row.modules.map((module) => (
        <InlineParts
          key={module.credit_unit_id}
          className={noteCss}
          parts={[module.course_name, module.course_module_name]}
        />
      ))}
      {(row.is_enrolment_list_empty || row.is_fetch_failing) && (
        <span className={rowCss}>
          {row.is_enrolment_list_empty && (
            <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
              {t("credit-registration-admin-enrolment-list-empty")}
            </Badge>
          )}
          {row.is_fetch_failing && (
            <Badge tone={TONE.DANGER} size={BADGE_COMPACT}>
              {t("credit-registration-admin-fetch-failing")}
            </Badge>
          )}
        </span>
      )}
      {row.is_fetch_failing && row.last_error && (
        <span className={noteCss}>{listingErrorLabel(t, row.last_error)}</span>
      )}
      {row.retry_not_before && (
        <span className={noteCss}>
          {t("credit-registration-admin-enrolment-checks-backoff-note")}{" "}
          <ScheduledTime at={row.retry_not_before} />
        </span>
      )}
    </span>
  )
}

const CourseCodeTable: React.FC<{ rows: AccountLinkingCourseCode[]; labelledBy: string }> = ({
  rows,
  labelledBy,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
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
          meta: { grow: true, minWidth: "10rem" },
          cell: ({ row: { original: row } }) => <CourseCodeCell row={row} />,
        },
        {
          id: COLUMN_ID.pressedWaiting,
          header: t("credit-registration-admin-column-pressed-waiting"),
          meta: { align: ALIGN_END, minWidth: "7rem" },
          cell: ({ row: { original: row } }) => row.pressed_waiting_count,
        },
        {
          id: COLUMN_ID.lastFetched,
          header: t("credit-registration-admin-column-last-fetched"),
          meta: { minWidth: "9rem", nowrap: true },
          cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.last_fetched_at} />,
        },
        {
          id: COLUMN_ID.nextFetch,
          header: t("credit-registration-admin-column-next-fetch"),
          meta: { minWidth: "9rem" },
          cell: ({ row: { original: row } }) => (
            <span className={stackedCellCss}>
              <ScheduledTime at={row.next_fetch_at} />
              {row.fetch_requested_at && (
                <span className={noteCss}>{t("credit-registration-admin-fetch-requested")}</span>
              )}
            </span>
          ),
        },
        {
          id: COLUMN_ID.onEnrolmentList,
          header: t("credit-registration-admin-column-on-enrolment-list"),
          meta: { minWidth: "7rem" },
          // Counts a person once per implementation they enrolled on, unlike the findings.
          cell: ({ row: { original: row } }) =>
            row.last_listed_person_count === null || row.last_listed_person_count === undefined ? (
              <AbsentValue />
            ) : (
              t("credit-registration-admin-enrolment-count", {
                count: row.last_listed_person_count,
              })
            ),
        },
        {
          id: COLUMN_ID.whatHappened,
          header: t("credit-registration-admin-column-what-happened"),
          meta: { minWidth: "14rem" },
          cell: ({ row: { original: row } }) => <CourseCodeFindings row={row} />,
        },
        {
          id: COLUMN_ID.actions,
          header: t("label-actions"),
          meta: { minWidth: "6rem" },
          cell: ({ row: { original: row } }) => (
            <FetchEnrolmentListNowButton courseCode={row.course_code} />
          ),
        },
      ]}
    />
  )
}

const byPressersWaiting = (a: AccountLinkingCourseCode, b: AccountLinkingCourseCode): number =>
  b.pressed_waiting_count - a.pressed_waiting_count ||
  Number(b.is_fetch_failing) - Number(a.is_fetch_failing) ||
  a.course_code.localeCompare(b.course_code)

const isWorthALook = (row: AccountLinkingCourseCode): boolean =>
  row.pressed_waiting_count > 0 || row.is_fetch_failing

/** Each code's enrolment list, the codes someone waits on or that fail first; the rest collapsed. */
const CourseCodesSection: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const othersHeadingId = useId()
  const sorted = stats.course_codes.toSorted(byPressersWaiting)
  const active = sorted.filter((row) => isWorthALook(row))
  const others = sorted.filter((row) => !isWorthALook(row))
  const hash = useHashTarget(true)
  const othersExpansion = useOpenedByLink(
    others.some((row) => courseCodeAnchorId(row.course_code) === hash),
  )
  return (
    <SectionCard title={t("credit-registration-heading-course-codes")} titleId={headingId}>
      {active.length > 0 && <CourseCodeTable rows={active} labelledBy={headingId} />}
      {others.length > 0 && (
        <Disclosure
          title={
            <span id={othersHeadingId}>
              {t("credit-registration-admin-other-course-codes", { count: others.length })}
            </span>
          }
          variant={PLAIN_DISCLOSURE}
          {...othersExpansion}
        >
          <CourseCodeTable rows={others} labelledBy={othersHeadingId} />
        </Disclosure>
      )}
    </SectionCard>
  )
}

/** Students without a linked number who have not pressed "I have enrolled", for support lookups. */
const OtherWaitingStudentsSection: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const rows = stats.waiting_students.filter((row) => row.engagement !== "pressed")
  const total = stats.engagement_counts.visited + stats.engagement_counts.not_started
  if (total === 0) {
    return null
  }
  return (
    <SectionCard
      collapsible
      title={t("credit-registration-heading-other-waiting-students", { count: total })}
      titleId={headingId}
    >
      <div className={sectionCss}>
        {rows.length < total && (
          <p className={noteCss}>
            {t("credit-registration-admin-waiting-students-shown", {
              shown: rows.length,
              total,
            })}
          </p>
        )}
        <Table
          labelledBy={headingId}
          responsive={TABLE_STACK}
          rowKey={(row) => row.credit_registration_id}
          rows={rows}
          columns={[
            {
              id: COLUMN_ID.student,
              header: t("label-student"),
              meta: { minWidth: STUDENT_COLUMN_MIN_WIDTH },
              cell: ({ row: { original: row } }) => (
                <StudentCell
                  row={row}
                  href={creditRegistrationItemRoute(row.credit_registration_id)}
                />
              ),
            },
            {
              id: COLUMN_ID.course,
              header: t("label-course"),
              meta: { grow: true, minWidth: "12rem" },
              cell: ({ row: { original: row } }) => (
                <span className={stackedCellCss}>
                  <span className={breakAnywhereCss}>{row.course_name}</span>
                  <InlineParts
                    className={noteCss}
                    parts={moduleSubtitleParts(row.course_module_name, row.uh_course_code)}
                  />
                </span>
              ),
            },
            {
              id: COLUMN_ID.studentActivity,
              header: t("credit-registration-admin-student-activity"),
              meta: { minWidth: "8rem" },
              cell: ({ row: { original: row } }) => engagementLabel(t, row.engagement),
            },
            {
              id: COLUMN_ID.creditRegistrationCompleted,
              header: t("label-credit-registration-completed"),
              meta: { minWidth: "8rem", nowrap: true },
              cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.completion_date} />,
            },
            {
              id: COLUMN_ID.creditRegistrationVisitedPage,
              header: t("label-credit-registration-visited-page"),
              meta: { minWidth: "8rem", nowrap: true },
              cell: ({ row: { original: row } }) =>
                row.last_visited_at ? <ZonedTimestamp at={row.last_visited_at} /> : null,
            },
          ]}
        />
      </div>
    </SectionCard>
  )
}

/** The newest linking emails one by one, collapsed behind the totals. */
const RecentLinkingEmailsBlock: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <Disclosure
      title={<span id={headingId}>{t("credit-registration-heading-recent-linking-emails")}</span>}
      variant={PLAIN_DISCLOSURE}
    >
      <div className={subsectionCss}>
        <Table
          labelledBy={headingId}
          responsive={TABLE_STACK}
          rowKey={(row) => row.id}
          rows={stats.recent_linking_emails}
          emptyState={t("credit-registration-admin-no-linking-emails")}
          columns={[
            {
              id: COLUMN_ID.course,
              header: t("label-course"),
              meta: { grow: true, minWidth: "10rem" },
              cell: ({ row: { original: row } }) => (
                <span className={stackedCellCss}>
                  <span className={breakAnywhereCss}>{row.course_name}</span>
                  <span className={noteCss}>
                    <EmailAddress address={row.emailed_to} />
                  </span>
                </span>
              ),
            },
            {
              id: COLUMN_ID.creditRegistrationClaimedAt,
              header: t("label-credit-registration-claimed-at"),
              meta: { minWidth: "8rem", nowrap: true },
              cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.claimed_at} />,
            },
            {
              id: COLUMN_ID.creditRegistrationQueuedAt,
              header: t("label-credit-registration-queued-at"),
              meta: { minWidth: "8rem", nowrap: true },
              cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.queued_at} />,
            },
            {
              id: COLUMN_ID.sendStatusHeader,
              header: t("credit-registration-admin-send-status-header"),
              meta: { minWidth: "10rem" },
              cell: ({ row: { original: row } }) => (
                <LinkingEmailSendStatus report={row.send_status} />
              ),
            },
            {
              id: COLUMN_ID.creditRegistrationLastError,
              header: t("label-credit-registration-last-error"),
              meta: { minWidth: "12rem", nowrap: false },
              cell: ({ row: { original: row } }) =>
                row.last_error_message ? (
                  <span className={cx(noteCss, codeValueCss)}>{row.last_error_message}</span>
                ) : (
                  <AbsentValue />
                ),
            },
          ]}
        />
      </div>
    </Disclosure>
  )
}

/** Both remedies for one stale row, out of the row's way until they are asked for. */
const StaleAddressActions: React.FC<{
  row: AccountLinkingStaleAddress
  canResend: boolean
}> = ({ row, canResend }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isResendOpen, setResendOpen] = useState(false)
  const [isLinkOpen, setLinkOpen] = useState(false)
  const resendItem = {
    key: RESEND_ITEM,
    label: t("button-text-resend-linking-email"),
    onAction: () => setResendOpen(true),
  }
  const linkItem = {
    key: LINK_BY_HAND_ITEM,
    label: t("credit-registration-admin-manual-link-title"),
    onAction: () => setLinkOpen(true),
  }
  return (
    <>
      <Menu
        aria-label={t("credit-registration-admin-row-actions", { student: row.student_number })}
        items={canResend ? [resendItem, linkItem] : [linkItem]}
      />
      <AdminResendLinkingEmailDialog
        isOpen={isResendOpen}
        onClose={() => setResendOpen(false)}
        studentNumber={row.student_number}
        courseOrTargetId={row.course_or_target_id}
        courseName={row.course_name}
      />
      {isLinkOpen && (
        <AdminManualLinkDialog
          isOpen
          onClose={() => setLinkOpen(false)}
          studentNumber={row.student_number}
        />
      )}
    </>
  )
}

/** The addresses one person's mails went to, kept off the row until the reader asks for them. */
const StaleAddressSends: React.FC<{ row: AccountLinkingStaleAddress }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- list-style: none makes VoiceOver drop the implicit list role
    <ul className={addressListCss} role="list">
      {row.sends.map((send, index) => (
        <li key={`${send.address}:${index}`} className={rowCss}>
          <span>{send.address}</span>
          {/* Only the failed send is an exception worth a pill; a sent or queued one is routine. */}
          {send.send_status === SEND_FAILED ? (
            <Badge tone={TONE.DANGER} size={BADGE_COMPACT}>
              {sendStatusLabel(t, send.send_status)}
            </Badge>
          ) : (
            <span className={noteCss}>{sendStatusLabel(t, send.send_status)}</span>
          )}
        </li>
      ))}
    </ul>
  )
}

/** People every email the caps allow has gone to without a link, collapsed: an address may be outdated. */
const StaleAddressBlock: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const addressSummary = (row: AccountLinkingStaleAddress): string => {
    const addressCount = new Set(row.sends.map((send) => send.address)).size
    return row.sends.some((send) => send.send_status === SEND_FAILED)
      ? t("credit-registration-admin-addresses-sending-failed", { count: addressCount })
      : t("credit-registration-admin-addresses-all-sent", { count: addressCount })
  }
  const headingId = useId()
  return (
    <Disclosure
      title={
        <span id={headingId}>
          {t("credit-registration-heading-stale-addresses", {
            max: stats.max_mails_per_person_and_course,
          })}
        </span>
      }
      summary={<span className={noteCss}>{stats.stale_addresses.length}</span>}
      variant={PLAIN_DISCLOSURE}
    >
      <div className={subsectionCss}>
        <Table
          labelledBy={headingId}
          responsive={TABLE_STACK}
          rowKey={(row) => `${row.student_number}:${row.course_or_target_id}`}
          rows={stats.stale_addresses}
          emptyState={t("credit-registration-admin-no-stale-addresses")}
          expandableRow={(row) => <StaleAddressSends row={row} />}
          columns={[
            {
              id: COLUMN_ID.studentNumber,
              header: t("label-student-number"),
              meta: { minWidth: "7rem", nowrap: true },
              cell: ({ row: { original: row } }) => (
                <span className={codeValueCss}>{row.student_number}</span>
              ),
            },
            {
              id: COLUMN_ID.course,
              header: t("label-course"),
              meta: { grow: true, minWidth: "12rem" },
              cell: ({ row: { original: row } }) => (
                <span className={breakAnywhereCss}>{row.course_name}</span>
              ),
            },
            {
              id: COLUMN_ID.creditRegistrationAddressesTried,
              header: t("label-credit-registration-addresses-tried"),
              meta: { minWidth: "10rem" },
              cell: ({ row: { original: row } }) => addressSummary(row),
            },
            {
              id: COLUMN_ID.creditRegistrationLastSent,
              header: t("label-credit-registration-last-sent"),
              meta: { minWidth: "8rem", nowrap: true },
              cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.last_sent_at} />,
            },
            {
              id: COLUMN_ID.actions,
              header: t("label-actions"),
              meta: { minWidth: "5rem" },
              cell: ({ row: { original: row } }) => (
                <StaleAddressActions row={row} canResend={stats.account_linking_enabled} />
              ),
            },
          ]}
        />
        <div className={rowCss}>
          <AdminManualLinkButton />
        </div>
      </div>
    </Disclosure>
  )
}

/** Row-actions menu holding one item, plus any dialog that item opens. */
const SingleActionMenu: React.FC<{
  student: string
  item: MenuItemDescriptor
  children?: React.ReactNode
}> = ({ student, item, children }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <>
      <Menu aria-label={t("credit-registration-admin-row-actions", { student })} items={[item]} />
      {children}
    </>
  )
}

const DismissConflictAction: React.FC<{ row: StudyRegistryStudentNumberConflict }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const queryClient = useQueryClient()
  const { item, dialog } = useReasonConfirmAction({
    auditAction: AUDIT_ACTION.DISMISS_STUDY_REGISTRY_CONFLICT,
    mutationFn: (fields) =>
      adminDismissStudyRegistryConflict({
        path: { conflict_id: row.id },
        body: { reason: fields.reason },
      }),
    invalidate: () =>
      void queryClient.invalidateQueries({ queryKey: getAccountLinkingStatsQueryKey() }),
    buttonLabel: t("button-text-dismiss"),
    dialogTitle: t("credit-registration-admin-dismiss-conflict-title"),
    dialogMessage: t("credit-registration-admin-dismiss-conflict-warning", {
      number: row.reported_student_number,
    }),
  })
  return (
    <SingleActionMenu student={row.reported_student_number} item={item}>
      {dialog}
    </SingleActionMenu>
  )
}

/** Numbers the study registry reported that an existing link kept us from linking. */
const StudyRegistryConflictBlock: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <SectionCard
      title={t("credit-registration-heading-study-registry-conflicts")}
      titleId={headingId}
    >
      <p className={cx(noteCss, proseCss)}>
        {t("credit-registration-admin-study-registry-conflicts-note")}
      </p>
      <Table<StudyRegistryStudentNumberConflict>
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => row.id}
        rows={stats.study_registry_conflicts}
        emptyState={t("credit-registration-admin-no-study-registry-conflicts")}
        columns={[
          {
            id: COLUMN_ID.student,
            header: t("label-student"),
            meta: { minWidth: STUDENT_COLUMN_MIN_WIDTH },
            cell: ({ row: { original: row } }) => (
              <StudentCell row={{ ...row, email: row.user_email ?? null }} />
            ),
          },
          {
            id: COLUMN_ID.creditRegistrationReportedStudentNumber,
            header: t("label-credit-registration-reported-student-number"),
            meta: { minWidth: "8rem", nowrap: true },
            cell: ({ row: { original: row } }) => (
              <span className={codeValueCss}>{row.reported_student_number}</span>
            ),
          },
          {
            id: COLUMN_ID.course,
            header: t("label-course"),
            meta: { grow: true, minWidth: "10rem" },
            cell: ({ row: { original: row } }) => (
              <span className={breakAnywhereCss}>{row.course_name}</span>
            ),
          },
          {
            id: COLUMN_ID.creditRegistrationConflictingLink,
            header: t("label-credit-registration-conflicting-link"),
            meta: { minWidth: "12rem" },
            cell: ({ row: { original: row } }) => (
              <div className={stackedCellCss}>
                <span className={codeValueCss}>{row.conflicting_link_student_number}</span>
                <InlineParts
                  className={noteCss}
                  parts={[
                    row.conflicting_link_user_id === row.user_id
                      ? t("credit-registration-admin-conflict-same-account")
                      : (row.conflicting_link_user_email ?? row.conflicting_link_user_id),
                    verificationMethodLabel(t, row.conflicting_link_verified_via),
                  ]}
                />
              </div>
            ),
          },
          {
            id: COLUMN_ID.creditRegistrationReportedAt,
            header: t("label-credit-registration-reported-at"),
            meta: { minWidth: "8rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.created_at} />,
          },
          {
            id: COLUMN_ID.actions,
            header: t("label-actions"),
            meta: { minWidth: "5rem" },
            cell: ({ row: { original: row } }) => <DismissConflictAction row={row} />,
          },
        ]}
      />
    </SectionCard>
  )
}

const UnlinkAction: React.FC<{ verifiedStudentNumberId: string; number: string }> = ({
  verifiedStudentNumberId,
  number,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const invalidateAfterLinkingChange = useInvalidateAfterLinkingChange()
  const { item, dialog } = useReasonConfirmAction({
    auditAction: AUDIT_ACTION.UNLINK_STUDENT_NUMBER,
    mutationFn: (fields) =>
      adminUnlinkStudentNumber({
        path: { verified_student_number_id: verifiedStudentNumberId },
        body: { reason: fields.reason },
      }),
    // Unlinking recomputes preconditions synchronously, so registration state moves too.
    invalidate: () => void invalidateAfterLinkingChange(),
    buttonLabel: t("button-text-unlink"),
    dialogTitle: t("button-text-unlink"),
    dialogMessage: t("credit-registration-admin-unlink-warning", { number }),
    isDestructive: true,
  })

  return (
    <>
      <Menu
        aria-label={t("credit-registration-admin-row-actions", { student: number })}
        items={[item]}
      />
      {dialog}
    </>
  )
}

const RecentClaimsBlock: React.FC<{
  verifiedVia: StudentNumberVerificationMethod
  labelledBy: string
}> = ({ verifiedVia, labelledBy }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const paginationInfo = usePaginationInfo(CLAIMS_PER_PAGE)
  const numbersQuery = useAdminVerifiedStudentNumbers({
    page: paginationInfo.page,
    limit: paginationInfo.limit,
    verified_via: verifiedVia,
  })
  return (
    <div className={subsectionCss}>
      <QueryResult
        query={numbersQuery}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={subsectionCss}
      >
        {(page) => {
          // A link made by hand rests on no address.
          const sentToColumn: TableColumnDef<(typeof page.data)[number]>[] =
            verifiedVia === ADMIN_MANUAL
              ? []
              : [
                  {
                    id: COLUMN_ID.sentTo,
                    header: t("credit-registration-admin-column-sent-to"),
                    meta: { minWidth: "14rem" },
                    cell: ({ row: { original: row } }) =>
                      row.verified_via_email ? (
                        <EmailAddress address={row.verified_via_email} />
                      ) : (
                        <AbsentValue />
                      ),
                  },
                ]
          // Only manual links carry one, so on most pages the column would be empty end to end.
          const reasonColumn: TableColumnDef<(typeof page.data)[number]>[] = page.data.some(
            (row) => row.link_reason,
          )
            ? [
                {
                  id: COLUMN_ID.reason,
                  header: t("label-reason"),
                  meta: { grow: true, minWidth: "14rem", nowrap: false },
                  cell: ({ row: { original: row } }) => row.link_reason ?? <AbsentValue />,
                },
              ]
            : []
          return (
            <>
              <Table
                labelledBy={labelledBy}
                responsive={TABLE_STACK}
                rowKey={(row) => row.id}
                rows={page.data}
                emptyState={t("credit-registration-admin-no-links-yet")}
                columns={[
                  {
                    id: COLUMN_ID.studentNumber,
                    header: t("label-student-number"),
                    meta: { minWidth: "7rem", nowrap: true },
                    cell: ({ row: { original: row } }) => (
                      <span className={codeValueCss}>{row.student_number}</span>
                    ),
                  },
                  {
                    id: COLUMN_ID.student,
                    header: t("label-student"),
                    meta: { grow: reasonColumn.length === 0, minWidth: STUDENT_COLUMN_MIN_WIDTH },
                    cell: ({ row: { original: row } }) => (
                      <StudentCell row={{ ...row, email: row.user_email ?? null }} />
                    ),
                  },
                  ...sentToColumn,
                  {
                    id: COLUMN_ID.time,
                    header: t("label-time"),
                    meta: { minWidth: "8rem", nowrap: true },
                    cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.verified_at} />,
                  },
                  ...reasonColumn,
                  {
                    id: COLUMN_ID.actions,
                    header: t("label-actions"),
                    meta: { minWidth: "5rem" },
                    cell: ({ row: { original: row } }) => (
                      <UnlinkAction verifiedStudentNumberId={row.id} number={row.student_number} />
                    ),
                  },
                ]}
              />
              <Pagination
                page={paginationInfo.page}
                onPageChange={paginationInfo.setPage}
                itemsPerPage={paginationInfo.limit}
                onItemsPerPageChange={paginationInfo.setLimit}
                totalPages={page.total_pages}
                totalItems={page.total_count}
                itemsPerPageOptions={ADMIN_PAGE_SIZE_OPTIONS}
              />
            </>
          )
        }}
      </QueryResult>
    </div>
  )
}

/** Links made by linking email or by hand, one by one; the study registry import as a total. */
const RecentLinksSection: React.FC<{ stats: AccountLinkingStats }> = ({ stats }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const [method, setMethod] = useState<(typeof RECENT_LINK_METHODS)[number]>(RECENT_LINK_METHODS[0])
  const totalOf = (via: StudentNumberVerificationMethod) =>
    stats.links_total_by_method.find((row) => row.verified_via === via)?.count ?? 0
  return (
    <SectionCard title={t("credit-registration-heading-recent-claims")} titleId={headingId}>
      <FilterChipGroup
        label={t("credit-registration-heading-recent-claims")}
        selectionMode={SINGLE_SELECTION}
        value={method}
        onChange={(value) =>
          setMethod(RECENT_LINK_METHODS.find((via) => via === value) ?? RECENT_LINK_METHODS[0])
        }
        options={RECENT_LINK_METHODS.map((via) => ({
          id: via,
          label: verificationMethodLabel(t, via) ?? via,
          count: totalOf(via),
        }))}
      />
      <p className={noteCss}>
        {t("credit-registration-admin-study-registry-links-total", {
          count: totalOf(STUDY_REGISTRY),
        })}
      </p>
      <RecentClaimsBlock verifiedVia={method} labelledBy={headingId} />
    </SectionCard>
  )
}

/**
 * Linking a student number, led by the students who pressed "I have enrolled" and still have none.
 * Their stuck cases are worked on Needs attention; this page is the context around them.
 */
const AccountLinkingSection: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const statsQuery = useAccountLinkingStats(LINKING_STATS_WINDOW_DAYS)

  return (
    <QueryResult
      query={statsQuery}
      refreshIndicator={QUIET_REFRESH}
      contentClassName={sectionCardsCss}
    >
      {(stats) => {
        // From the response, not the request: the endpoint decides what window it measured.
        const windowDays = Math.round(stats.window_secs / DAY_SECS)
        return (
          <>
            <HealthBanner stats={stats} />
            {stats.account_linking_since && (
              <div className={spacedRowCss}>
                <p className={cx(noteCss, proseCss)}>
                  <Trans
                    t={t}
                    i18nKey="credit-registration-admin-account-linking-since"
                    components={{ time: <ZonedTimestamp at={stats.account_linking_since} /> }}
                  />
                </p>
                <AdminSendLinkingEmailButton />
              </div>
            )}
            <WaitingCounts stats={stats} />
            {stats.waiting_on_old_account_count > 0 && (
              <p className={noteCss}>
                {t("credit-registration-admin-waiting-on-old-account", {
                  count: stats.waiting_on_old_account_count,
                })}
              </p>
            )}
            <PressersSection stats={stats} />
            <LinkingEmailsSection stats={stats} windowDays={windowDays} />
            <CourseCodesSection stats={stats} />
            {stats.study_registry_conflicts.length > 0 && (
              <StudyRegistryConflictBlock stats={stats} />
            )}
            <OtherWaitingStudentsSection stats={stats} />
            <RecentLinksSection stats={stats} />
          </>
        )
      }}
    </QueryResult>
  )
}

export default AccountLinkingSection
