"use client"

import { css, cx } from "@emotion/css"
import { isEqual, omit } from "lodash"
import { useParams } from "next/navigation"
import React, { useId, useMemo } from "react"
import { useTranslation } from "react-i18next"

import { useRegisterBreadcrumbs } from "@/components/breadcrumbs/useRegisterBreadcrumbs"
import AbsentValue from "@/components/credit-registration/AbsentValue"
import {
  enrolmentRouteLabel,
  notificationKindLabel,
  sendStatusLabel,
} from "@/components/credit-registration/admin/adminCreditRegistrationCopy"
import {
  useAdminCreditRegistration,
  useCreditRegistrationAdminActions,
} from "@/components/credit-registration/admin/adminCreditRegistrationHooks"
import { auditForStudentHref } from "@/components/credit-registration/admin/adminLinks"
import AdminTransitionBlock from "@/components/credit-registration/admin/AdminTransitionBlock"
import AttentionRowActions from "@/components/credit-registration/admin/AttentionRowActions"
import { AttentionRowResultsProvider } from "@/components/credit-registration/admin/attentionRowResults"
import EnrolmentVerdictsSection from "@/components/credit-registration/admin/EnrolmentVerdictsSection"
import { buildJourney } from "@/components/credit-registration/admin/journeyPhases"
import LinkingMethodLabel from "@/components/credit-registration/admin/LinkingMethodLabel"
import { lookIntoPlacement } from "@/components/credit-registration/admin/lookIntoPlacement"
import ManualLinkingEmailSendLines from "@/components/credit-registration/admin/ManualLinkingEmailSendLines"
import RegistrationJourney from "@/components/credit-registration/admin/RegistrationJourney"
import { withdrawalToCancel } from "@/components/credit-registration/admin/subjectWithdrawal"
import SubjectWithdrawalNotice from "@/components/credit-registration/admin/SubjectWithdrawalNotice"
import { RegistrationCallItem } from "@/components/credit-registration/admin/SuotarApiCallDetail"
import { CallStatusCell } from "@/components/credit-registration/admin/suotarCallColumns"
import {
  buildTimeline,
  eventSentence,
  selectedEnrolmentSummary,
} from "@/components/credit-registration/admin/timelineRows"
import type { TimelineContext } from "@/components/credit-registration/admin/timelineRows"
import { timelineStepLabel } from "@/components/credit-registration/admin/timelineSteps"
import { useRegistrationPageTitle } from "@/components/credit-registration/admin/useRegistrationPageTitle"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import {
  ALIGN_END,
  CREDIT_REGISTRATION_NS,
  PLAIN_DISCLOSURE,
  QUIET_REFRESH,
  STACKED,
  TABLE_STACK,
  TONE,
} from "@/components/credit-registration/constants"
import type { CreditRegistrationTFunction } from "@/components/credit-registration/constants"
import { registrationGradeLabel } from "@/components/credit-registration/creditRegistrationCopy"
import { EmailAddress } from "@/components/credit-registration/EmailAddress"
import RegistrationSisuCard from "@/components/credit-registration/sisu/RegistrationSisuCard"
import { sisuCauseLink } from "@/components/credit-registration/sisu/sisuJourney"
import {
  breakAnywhereCss,
  codeValueCss,
  noteCss,
  pageTitleCss,
  rowCss,
  sectionCardsCss,
  sectionHeaderCss,
  stackedCellCss,
  subsectionCss,
} from "@/components/credit-registration/styles"
import {
  formatZonedTimestamp,
  ZonedTimestamp,
} from "@/components/credit-registration/ZonedTimestamp"
import type {
  AdminCreditRegistrationDetails,
  AdminCreditRegistrationEvent,
  AdminCreditRegistrationRow,
  AdminLinkingEmail,
  AdminMoocfiCompletion,
  AdminNotificationEmail,
  AdminSuotarApiCall,
  CreditRegistrationAdminActionRow,
  CreditRegistrationAttentionItem,
  SubjectWithdrawal,
} from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { isAppApiError } from "@/shared-module/common/errors/AppApiError"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { isRecord } from "@/shared-module/common/utils/objects"
import {
  creditRegistrationCourseRoute,
  creditRegistrationItemRoute,
  creditRegistrationRegistrationsRoute,
  manageCourseRoute,
} from "@/shared-module/common/utils/routes"
import type { DescriptionListItem, TableColumnDef } from "@/shared-module/components"
import {
  Badge,
  CopyButton,
  DescriptionList,
  Disclosure,
  Link,
  QueryResult,
  SectionCard,
  Table,
} from "@/shared-module/components"

/** The actor names the timeline needs; older actions are a click away in the audit log. */
const AUDIT_ROWS = 25

/** A stable empty page, so the actor lookup below is not rebuilt on every render. */
const NO_ACTIONS: CreditRegistrationAdminActionRow[] = []

const idRowCss = cx(
  rowCss,
  css`
    gap: var(--space-2);
  `,
)

/** Identity and timing side by side once there is room, rather than one column padded with air. */
const factsGridCss = css`
  display: grid;
  gap: var(--space-5) var(--space-7);

  ${respondToOrLarger.lg} {
    grid-template-columns: 1fr 1fr;
  }
`

const JOIN_IDENTIFIERS = "\n"

/** Each id is copyable on its own, and all of them together: these get quoted into tickets and SQL consoles. */
const IdentifierList: React.FC<{ row: AdminCreditRegistrationRow }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  // The registration's own id is in the page header; this is everything else it points at.
  const identifiers: { label: string; value: string | null | undefined }[] = [
    {
      label: t("label-credit-registration-completion-id"),
      value: row.course_module_completion_id,
    },
    { label: t("label-credit-registration-enrolment"), value: row.selected_enrolment_id },
    {
      label: t("credit-registration-admin-submitted-attainment-id"),
      value: row.submitted_attainment_id,
    },
    { label: t("credit-registration-admin-registry-attainment-id"), value: row.sisu_attainment_id },
    { label: t("label-user-id"), value: row.user_id },
    { label: t("label-course-module-id"), value: row.course_module_id },
  ]
  const present = identifiers.filter((identifier): identifier is { label: string; value: string } =>
    Boolean(identifier.value),
  )
  return (
    <Disclosure
      title={t("credit-registration-heading-identifiers")}
      summary={
        <span className={noteCss}>
          {t("credit-registration-admin-identifier-count", { count: present.length })}
        </span>
      }
      variant={PLAIN_DISCLOSURE}
    >
      <div className={subsectionCss}>
        <CopyButton
          value={present
            .map((identifier) => `${identifier.label}: ${identifier.value}`)
            .join(JOIN_IDENTIFIERS)}
          label={t("credit-registration-admin-copy-all-identifiers")}
        />
        <DescriptionList
          layout={STACKED}
          items={present.map((identifier) => ({
            label: identifier.label,
            value: (
              <span className={rowCss}>
                <span className={codeValueCss}>{identifier.value}</span>
                <CopyButton
                  value={identifier.value}
                  label={t("credit-registration-admin-copy-identifier", {
                    label: identifier.label,
                  })}
                />
              </span>
            ),
          }))}
        />
      </div>
    </Disclosure>
  )
}

const HeaderSection: React.FC<{
  row: AdminCreditRegistrationRow
  actionItem: CreditRegistrationAttentionItem | null
  withdrawal: SubjectWithdrawal | null
  isLive: boolean
  updatedAt: number
}> = ({ row, actionItem, withdrawal, isLive, updatedAt }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <div className={sectionHeaderCss}>
      <h1 className={pageTitleCss}>{formatUserName(row) || t("missing-name")}</h1>
      <span className={rowCss}>
        {row.course_id ? (
          <Link href={manageCourseRoute(row.course_id)} className={breakAnywhereCss}>
            {row.course_name}
          </Link>
        ) : (
          <span className={breakAnywhereCss}>{row.course_name}</span>
        )}
        {row.course_module_name ? (
          <span className={breakAnywhereCss}>{row.course_module_name}</span>
        ) : null}
      </span>
      <CourseCodeLine row={row} />
      <Link href={creditRegistrationCourseRoute(row.course_or_target_id)} prefetch={false}>
        {t("credit-registration-admin-open-course-page")}
      </Link>
      <span className={idRowCss}>
        <span className={cx(noteCss, codeValueCss)}>{row.id}</span>
        <CopyButton
          value={row.id}
          label={t("credit-registration-admin-copy-identifier", {
            label: t("label-credit-registration-registration"),
          })}
        />
        {isLive && (
          <span className={noteCss}>
            {t("credit-registration-admin-live-updated")}{" "}
            <ZonedTimestamp at={new Date(updatedAt).toISOString()} />
          </span>
        )}
      </span>
      {actionItem && withdrawal && (
        <SubjectWithdrawalNotice
          withdrawal={withdrawal}
          isLookIntoOffered={lookIntoPlacement(actionItem) !== null}
        />
      )}
      {actionItem && <AttentionRowActions item={actionItem} isRegistrationPage />}
    </div>
  )
}

const codeValue = (code: string | null) =>
  code ? <code className={codeValueCss}>{code}</code> : <AbsentValue />

/**
 * The course code now, and the one sent to Sisu as well when a later edit set them apart: support
 * looks the course up in Sisu by it.
 */
const CourseCodeLine: React.FC<{ row: AdminCreditRegistrationRow }> = ({ row }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const current = row.current_uh_course_code?.trim() || null
  const submitted = row.uh_course_code?.trim() || null
  const isDifferent = submitted !== null && submitted.toUpperCase() !== current?.toUpperCase()
  return (
    <span className={rowCss}>
      <span>
        {isDifferent
          ? t("credit-registration-admin-current-course-code-label")
          : t("credit-registration-admin-course-code-label")}{" "}
        {codeValue(current)}
      </span>
      {isDifferent && (
        <span>
          {t("credit-registration-admin-submitted-course-code-label")} {codeValue(submitted)}
        </span>
      )}
    </span>
  )
}

/** Where an older attempt's page points: the attempt that replaced it. */
const SupersededCard: React.FC<{ details: AdminCreditRegistrationDetails }> = ({ details }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const row = details.registration
  const replacement = details.attempts.find((attempt) => attempt.id === row.superseded_by_id)
  return (
    <SectionCard
      title={
        replacement
          ? t("credit-registration-admin-replaced-by-attempt", { n: replacement.attempt_number })
          : t("credit-registration-admin-replaced")
      }
      titleId={headingId}
      meta={t("credit-registration-admin-superseded-was", {
        state: timelineStepLabel(t, row.timeline_step),
      })}
    >
      {row.superseded_by_id && (
        <Link href={creditRegistrationItemRoute(row.superseded_by_id)} prefetch={false}>
          {t("credit-registration-admin-open-replacement")}
        </Link>
      )}
    </SectionCard>
  )
}

/** Who took the registration off Needs attention, when and why; null unless that still holds. */
const DismissalNote: React.FC<{ attention: AdminCreditRegistrationDetails["attention"] }> = ({
  attention,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (attention?.standing !== "dismissed" || !attention.dismissed_at) {
    return null
  }
  return (
    <p className={noteCss}>
      {t("credit-registration-admin-status-dismissed", {
        name:
          formatUserName({
            first_name: attention.dismissed_by_first_name,
            last_name: attention.dismissed_by_last_name,
          }) || t("missing-name"),
        time: formatZonedTimestamp(new Date(attention.dismissed_at)),
        reason: attention.dismissal_reason ?? "",
      })}
    </p>
  )
}

/** The hand actions on a registration the Needs attention queue does not hold. */
const ActionsSection: React.FC<{
  details: AdminCreditRegistrationDetails
  withdrawal: SubjectWithdrawal | null
}> = ({ details, withdrawal }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <SectionCard title={t("label-actions")} titleId={headingId}>
      {withdrawal && <SubjectWithdrawalNotice withdrawal={withdrawal} isLookIntoOffered={false} />}
      <AdminTransitionBlock registration={details.registration} />
    </SectionCard>
  )
}

const FactsSection: React.FC<{
  details: AdminCreditRegistrationDetails
  context: TimelineContext
}> = ({ details, context }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const row = details.registration
  const studentNumber = row.verified_student_number ?? row.student_number
  const route = enrolmentRouteLabel(t, details.journey.enrolment_route)
  const realisation = selectedEnrolmentSummary(t, details.events, context)

  const identityItems: DescriptionListItem[] = [
    // The page heading is the student's name, so only the address is news here.
    {
      label: t("label-email"),
      value: row.email ? <EmailAddress address={row.email} /> : <AbsentValue />,
    },
    {
      label: t("label-student-number"),
      value: studentNumber ? (
        <span className={rowCss}>
          <span className={codeValueCss}>{studentNumber}</span>
          {row.verified_student_number_via && (
            <LinkingMethodLabel
              method={row.verified_student_number_via}
              linkedAt={row.verified_student_number_at}
            />
          )}
        </span>
      ) : (
        t("credit-registration-admin-not-linked")
      ),
    },
    ...(route ? [{ label: t("label-credit-registration-how-they-enrolled"), value: route }] : []),
    {
      label: t("label-credit-registration-grade"),
      value: row.grade_id
        ? registrationGradeLabel(t, row.grade_id, row.grade_scale_id)
        : t("credit-registration-admin-not-sent-yet"),
    },
    {
      label: t("label-credits"),
      value: row.credits ?? t("credit-registration-admin-not-sent-yet"),
    },
    // Next to the grade we sent, which is the comparison that explains a "no improvement" verdict.
    ...(details.not_improved_attainment
      ? [
          {
            label: t("label-credit-registration-registry-held-grade"),
            value: registrationGradeLabel(
              t,
              details.not_improved_attainment.grade_id,
              details.not_improved_attainment.grade_scale_id,
            ),
          },
        ]
      : []),
  ]

  const registrationItems: DescriptionListItem[] = [
    ...(realisation
      ? [{ label: t("label-credit-registration-course-unit-realisation"), value: realisation }]
      : []),
    ...(details.journey.sisu_enrolled_at
      ? [
          {
            label: t("label-credit-registration-sisu-enrolment-time"),
            value: <ZonedTimestamp at={details.journey.sisu_enrolled_at} />,
          },
        ]
      : []),
    // Failed sends and confirmation checks, not calls: one Sisu call carries many rows, so the
    // call table below counts more than these two do.
    ...(row.submit_retry_count > 0
      ? [{ label: t("label-credit-registration-failed-sends"), value: row.submit_retry_count }]
      : []),
    ...(row.verify_attempt_count > 0
      ? [
          {
            label: t("label-credit-registration-confirmation-checks"),
            value: row.verify_attempt_count,
          },
        ]
      : []),
    ...(row.error_code
      ? [
          {
            label: t("label-error-code"),
            // Untranslated on purpose: this is the identifier an operator quotes.
            value: <code className={codeValueCss}>{row.error_code}</code>,
          },
        ]
      : []),
    ...(details.attempts.length > 1
      ? [
          {
            label: t("credit-registration-heading-attempt-chain"),
            value: (
              <span className={rowCss}>
                {details.attempts
                  .toSorted((a, b) => a.attempt_number - b.attempt_number)
                  .map((attempt) =>
                    attempt.id === row.id ? (
                      <span key={attempt.id} aria-current="page">
                        {t("credit-registration-attempt-n", { n: attempt.attempt_number })}
                      </span>
                    ) : (
                      <Link
                        key={attempt.id}
                        href={creditRegistrationItemRoute(attempt.id)}
                        prefetch={false}
                      >
                        {t("credit-registration-attempt-n", { n: attempt.attempt_number })}
                      </Link>
                    ),
                  )}
              </span>
            ),
          },
        ]
      : []),
  ]

  return (
    <SectionCard
      title={t("credit-registration-heading-registration-facts")}
      titleId={headingId}
      actions={
        <Link href={auditForStudentHref(row.user_id)} prefetch={false}>
          {t("credit-registration-admin-all-actions-on-student")}
        </Link>
      }
    >
      <div className={factsGridCss}>
        <DescriptionList items={identityItems} />
        {registrationItems.length > 0 && <DescriptionList items={registrationItems} />}
      </div>
      <IdentifierList row={row} />
    </SectionCard>
  )
}

/** The mooc.fi completion behind a mooc.fi row, and how reporting the registration back went. */
const MoocfiCompletionSection: React.FC<{ completion: AdminMoocfiCompletion }> = ({
  completion,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()

  const completionItems: DescriptionListItem[] = [
    {
      label: t("label-moocfi-completion-id"),
      value: <span className={codeValueCss}>{completion.moocfi_completion_id}</span>,
    },
    {
      label: t("label-moocfi-raw-grade"),
      value: completion.raw_grade ? (
        <code className={codeValueCss}>{completion.raw_grade}</code>
      ) : (
        <AbsentValue />
      ),
    },
    ...(completion.tier !== null && completion.tier !== undefined
      ? [{ label: t("label-moocfi-tier"), value: completion.tier }]
      : []),
    {
      label: t("label-moocfi-checked-at"),
      value: <ZonedTimestamp at={completion.upstream_checked_at} />,
    },
    ...(completion.upstream_missing_at
      ? [
          {
            label: t("label-moocfi-missing-since"),
            value: <ZonedTimestamp at={completion.upstream_missing_at} />,
          },
        ]
      : []),
    ...(completion.registered_upstream_at
      ? [
          {
            label: t("label-moocfi-registered-elsewhere-at"),
            value: <ZonedTimestamp at={completion.registered_upstream_at} />,
          },
        ]
      : []),
    ...(completion.registered_equivalent_moocfi_completion_id
      ? [
          {
            label: t("label-moocfi-registered-equivalent"),
            value: (
              <span className={codeValueCss}>
                {completion.registered_equivalent_moocfi_completion_id}
              </span>
            ),
          },
        ]
      : []),
  ]

  const report = completion.registration_report
  const reportItems: DescriptionListItem[] = [
    {
      label: t("label-moocfi-reported-at"),
      value: report.reported_at ? (
        <ZonedTimestamp at={report.reported_at} />
      ) : report.is_skipped ? (
        t("credit-registration-admin-moocfi-not-reportable")
      ) : (
        t("credit-registration-admin-moocfi-not-reported")
      ),
    },
    ...(report.attempt_count > 0
      ? [{ label: t("label-moocfi-report-attempts"), value: report.attempt_count }]
      : []),
    ...(!report.reported_at && report.attempt_count > 0 && report.next_attempt_at
      ? [
          {
            label: t("label-moocfi-next-report-attempt"),
            value: <ZonedTimestamp at={report.next_attempt_at} />,
          },
        ]
      : []),
    ...(report.last_error
      ? [
          {
            label: t("label-credit-registration-last-error"),
            value: <code className={codeValueCss}>{report.last_error}</code>,
          },
        ]
      : []),
  ]

  return (
    <SectionCard title={t("credit-registration-heading-moocfi-completion")} titleId={headingId}>
      <div className={factsGridCss}>
        <DescriptionList items={completionItems} />
        <DescriptionList items={reportItems} />
      </div>
    </SectionCard>
  )
}

/** Suotar's codes and endpoint names are single words; breaking one mid-word makes it unreadable. */
const unbrokenCodeCss = css`
  white-space: nowrap;
  overflow-wrap: normal;
`

type Event = AdminCreditRegistrationEvent

interface CallRow {
  call: AdminSuotarApiCall
  event: Event | undefined
  /** Suotar answered this registration's item exactly as it did in the call before. */
  isSameAsPrevious: boolean
}

const REQUEST_ITEM_ID = "requestItemId"

/** The item's answer without its `requestItemId`, which is fresh on every call. */
const comparableItemResponse = (event: Event | undefined): unknown => {
  const response = isRecord(event?.details) ? event.details.response : undefined
  return isRecord(response) ? omit(response, REQUEST_ITEM_ID) : response
}

/** `calls` is newest first, so the call before each one is the next in the list. */
const toCallRows = (calls: AdminSuotarApiCall[], eventByCall: Map<string, Event>): CallRow[] =>
  calls.map((call, index) => {
    const event = eventByCall.get(call.id)
    const previous = calls.at(index + 1)
    const response = comparableItemResponse(event)
    const previousResponse = previous
      ? comparableItemResponse(eventByCall.get(previous.id))
      : undefined
    return {
      call,
      event,
      isSameAsPrevious:
        previous?.endpoint === call.endpoint &&
        response !== undefined &&
        isEqual(response, previousResponse),
    }
  })

/** What Suotar said about this registration, in plain words over its own code. */
const CallAnswer: React.FC<{
  row: CallRow
  context: TimelineContext
}> = ({ row, context }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const { call, event, isSameAsPrevious } = row
  return (
    <span className={cx(sectionHeaderCss)}>
      {event ? (
        <>
          <span>{eventSentence(t, event, context)}</span>
          {event.suotar_code && (
            <code className={cx(noteCss, codeValueCss, unbrokenCodeCss)}>{event.suotar_code}</code>
          )}
        </>
      ) : (
        <CallStatusCell call={call} />
      )}
      {isSameAsPrevious && (
        <span className={noteCss}>
          {t("credit-registration-admin-same-answer-as-previous-call")}
        </span>
      )}
    </span>
  )
}

const ApiCallSection: React.FC<{
  calls: AdminSuotarApiCall[]
  events: Event[]
  context: TimelineContext
}> = ({ calls, events, context }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const rows = useMemo(() => {
    const eventByCall = new Map(
      events.flatMap((event) =>
        event.kind === "suotar_response" && event.suotar_api_call_id
          ? [[event.suotar_api_call_id, event] as const]
          : [],
      ),
    )
    return toCallRows(calls, eventByCall)
  }, [calls, events])
  if (calls.length === 0) {
    return (
      <SectionCard title={t("credit-registration-heading-api-calls")} titleId={headingId}>
        <p className={noteCss}>{t("credit-registration-admin-api-calls-none")}</p>
      </SectionCard>
    )
  }
  return (
    <SectionCard
      title={t("credit-registration-heading-api-calls-count", { count: calls.length })}
      titleId={headingId}
    >
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => row.call.id}
        rows={rows}
        expandableRow={(row) => (
          <RegistrationCallItem suotarApiCallId={row.call.id} exchange={row.event?.details} />
        )}
        columns={[
          {
            id: COLUMN_ID.time,
            header: t("label-time"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.call.started_at} />,
          },
          {
            id: COLUMN_ID.what,
            header: t("credit-registration-admin-column-what"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) => (
              <code className={cx(codeValueCss, unbrokenCodeCss)}>{row.call.endpoint}</code>
            ),
          },
          {
            id: COLUMN_ID.answer,
            header: t("credit-registration-admin-column-answer"),
            meta: { grow: true, minWidth: "12rem" },
            cell: ({ row: { original: row } }) => <CallAnswer row={row} context={context} />,
          },
          {
            id: COLUMN_ID.durationMs,
            header: t("credit-registration-admin-column-duration-ms"),
            meta: { align: ALIGN_END, nowrap: true },
            cell: ({ row: { original: row } }) => row.call.duration_ms ?? <AbsentValue />,
          },
        ]}
      />
    </SectionCard>
  )
}

/** Every mail table shares a send-status, handed-over and retries column; only the rest differ. */
const sendStatusColumns = <T extends { send_status: AdminLinkingEmail["send_status"] }>(
  t: CreditRegistrationTFunction,
): [TableColumnDef<T>, TableColumnDef<T>, TableColumnDef<T>] => [
  {
    id: COLUMN_ID.sendStatusHeader,
    header: t("credit-registration-admin-send-status-header"),
    meta: { minWidth: "10rem" },
    cell: ({ row: { original: mail } }) => (
      <span className={stackedCellCss}>
        <span>{sendStatusLabel(t, mail.send_status.email_send_status)}</span>
        {mail.send_status.failure_code && (
          <code className={cx(noteCss, codeValueCss)}>{mail.send_status.failure_code}</code>
        )}
      </span>
    ),
  },
  {
    id: COLUMN_ID.creditRegistrationHandedOver,
    header: t("label-credit-registration-handed-over"),
    meta: { minWidth: "8rem", nowrap: true },
    cell: ({ row: { original: mail } }) => <ZonedTimestamp at={mail.send_status.sent_at} />,
  },
  {
    id: COLUMN_ID.creditRegistrationRetries,
    header: t("label-credit-registration-retries"),
    meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
    cell: ({ row: { original: mail } }) => mail.send_status.retry_count,
  },
]

const MailTable = <T extends { send_status: AdminLinkingEmail["send_status"] }>({
  mails,
  heading,
  rowKey,
  firstColumn,
  extraColumns = [],
}: {
  mails: T[]
  heading: string
  rowKey: (mail: T) => string
  firstColumn: TableColumnDef<T>
  extraColumns?: TableColumnDef<T>[]
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const [sendStatusColumn, handedOverColumn, retriesColumn] = sendStatusColumns<T>(t)
  if (mails.length === 0) {
    return null
  }
  return (
    <SectionCard title={heading} titleId={headingId}>
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={rowKey}
        rows={mails}
        columns={[firstColumn, sendStatusColumn, handedOverColumn, retriesColumn, ...extraColumns]}
      />
    </SectionCard>
  )
}

const LinkingSection: React.FC<{ mails: AdminLinkingEmail[] }> = ({ mails }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <MailTable
      mails={mails}
      heading={t("credit-registration-heading-linking-emails")}
      rowKey={(mail) => mail.id}
      firstColumn={{
        id: COLUMN_ID.email,
        header: t("label-email"),
        meta: { grow: true, minWidth: "12rem" },
        cell: ({ row: { original: mail } }) => <EmailAddress address={mail.emailed_to} />,
      }}
      extraColumns={[
        {
          id: COLUMN_ID.creditRegistrationTokenClaimed,
          header: t("label-credit-registration-token-claimed"),
          meta: { minWidth: "8rem", nowrap: true },
          cell: ({ row: { original: mail } }) =>
            mail.token_used_at ? (
              <ZonedTimestamp at={mail.token_used_at} />
            ) : (
              <Badge tone={TONE.NEUTRAL} size="compact">
                {t("credit-registration-admin-token-unclaimed")}
              </Badge>
            ),
        },
      ]}
    />
  )
}

const NotificationSection: React.FC<{ mails: AdminNotificationEmail[] }> = ({ mails }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <MailTable
      mails={mails}
      heading={t("credit-registration-heading-notification-emails")}
      // The kind is not unique: a second mail of the same kind is exactly what this table shows.
      rowKey={(mail) => mail.email_delivery_id}
      firstColumn={{
        id: COLUMN_ID.kind,
        header: t("label-kind"),
        meta: { grow: true, minWidth: "12rem" },
        cell: ({ row: { original: mail } }) => notificationKindLabel(t, mail.kind),
      }}
    />
  )
}

/** One completion end to end, told from whichever of its attempts the page is for. */
const RegistrationDetailPage: React.FC = () => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const params = useParams<{ registrationId: string }>()
  const detailsQuery = useAdminCreditRegistration(params.registrationId)
  // The events carry an actor id and no name; the log carries both.
  const actionsQuery = useCreditRegistrationAdminActions({
    target_id: params.registrationId,
    page: 1,
    limit: AUDIT_ROWS,
  })
  const actions = actionsQuery.data?.data ?? NO_ACTIONS
  const actorNames = useMemo(
    () =>
      new Map(
        actions.map((action) => [
          action.actor_user_id,
          formatUserName({
            first_name: action.actor_first_name,
            last_name: action.actor_last_name,
          }) ||
            (action.actor_email ?? action.actor_user_id),
        ]),
      ),
    [actions],
  )

  const details = detailsQuery.data
  const row = details?.registration
  const context = useMemo<TimelineContext>(
    () => ({
      actorName: (userId) => actorNames.get(userId),
      selectedEnrolmentId: details?.registration.selected_enrolment_id ?? null,
      language: i18n.language,
      attemptNumber: (registrationId) =>
        details?.attempts.find((attempt) => attempt.id === registrationId)?.attempt_number,
    }),
    [actorNames, details, i18n.language],
  )
  const phases = useMemo(
    () =>
      details
        ? buildJourney(
            t,
            details,
            buildTimeline(t, details.events, context),
            sisuCauseLink(t, details.attention?.sisu_cause),
          )
        : [],
    [t, details, context],
  )

  const studentName = row ? formatUserName(row) || t("missing-name") : null
  useRegistrationPageTitle(
    details,
    isAppApiError(detailsQuery.error) && detailsQuery.error.status === 404,
  )
  const crumbs = useMemo(
    () => [
      {
        isLoading: false as const,
        label: t("credit-registration-tab-registrations"),
        href: creditRegistrationRegistrationsRoute(),
      },
      studentName !== null
        ? {
            isLoading: false as const,
            label: studentName,
          }
        : { isLoading: true as const },
    ],
    [t, studentName],
  )
  useRegisterBreadcrumbs({ key: "credit-registration-item", order: 40, crumbs })

  return (
    <QueryResult query={detailsQuery} refreshIndicator={QUIET_REFRESH}>
      {(loaded) => {
        const problem = phases.find((phase) => phase.problem)?.problem ?? null
        const withdrawal = loaded.registration.superseded
          ? null
          : withdrawalToCancel({
              state: loaded.registration.state,
              subject_withdrawal: loaded.subject_withdrawal ?? null,
            })
        return (
          <AttentionRowResultsProvider>
            <div className={sectionCardsCss}>
              <HeaderSection
                row={loaded.registration}
                actionItem={loaded.registration.superseded ? null : (loaded.attention_item ?? null)}
                withdrawal={withdrawal}
                isLive={!loaded.registration.terminal_at}
                updatedAt={detailsQuery.dataUpdatedAt}
              />
              {loaded.registration.superseded && <SupersededCard details={loaded} />}
              {/* With a problem box, the note sits beside the problem instead. */}
              {!loaded.registration.superseded && !problem && (
                <DismissalNote attention={loaded.attention} />
              )}
              <RegistrationJourney
                phases={phases}
                attempts={{
                  currentId: loaded.registration.id,
                  count: loaded.attempts.length,
                  numberOf: context.attemptNumber,
                }}
                problemActions={
                  problem && !loaded.registration.superseded ? (
                    <>
                      <DismissalNote attention={loaded.attention} />
                      <ManualLinkingEmailSendLines
                        sends={loaded.manual_linking_email_sends}
                        variant="registration"
                      />
                    </>
                  ) : null
                }
              />
              {!loaded.registration.superseded && !loaded.attention_item && (
                <ActionsSection details={loaded} withdrawal={withdrawal} />
              )}
              <EnrolmentVerdictsSection
                registration={loaded.registration}
                verdicts={loaded.verdicts}
              />
              {loaded.sisu_setup && (
                <RegistrationSisuCard details={loaded} setup={loaded.sisu_setup} />
              )}
              <FactsSection details={loaded} context={context} />
              {loaded.moocfi_completion && (
                <MoocfiCompletionSection completion={loaded.moocfi_completion} />
              )}
              <ApiCallSection
                calls={loaded.suotar_api_calls}
                events={loaded.events}
                context={context}
              />
              <LinkingSection mails={loaded.linking_emails} />
              <NotificationSection mails={loaded.notification_emails} />
            </div>
          </AttentionRowResultsProvider>
        )
      }}
    </QueryResult>
  )
}

export default RegistrationDetailPage
