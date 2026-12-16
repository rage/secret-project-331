"use client"

import { css, cx } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { getCreditRegistrationDetailsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { CourseCreditRegistration } from "@/generated/api/types.generated"
import { useCourseStructure } from "@/hooks/useCourseStructure"
import { formatUserName } from "@/hooks/useUserDetails"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import {
  Badge,
  CopyButton,
  DescriptionList,
  Dialog,
  Disclosure,
  Link,
  QueryResult,
  RegistrationStatusHeadline,
  RelativeTime,
  Table,
} from "@/shared-module/components"

import { eventKindLabel } from "./admin/adminCreditRegistrationCopy"
import ResendLinkingEmailBlock from "./admin/ResendLinkingEmailBlock"
import { CREDIT_REGISTRATION_NS, PLAIN_DISCLOSURE, STACKED, TIME_COMPACT, TONE } from "./constants"
import {
  hasOnlyDefaultModule,
  registrationErrorTeacherHelp,
  registrationGradeLabel,
  registrationLedgerStateLabel,
  registrationStatusState,
  registrationStatusTeacherLabel,
  registrationTeacherExplanation,
} from "./creditRegistrationCopy"
import EnrolmentRecheckBlock from "./EnrolmentRecheckBlock"
import { verdictStatusLine } from "./enrolmentVerdictCopy"
import RetryCreditRegistrationBlock from "./RetryCreditRegistrationBlock"
import {
  codeValueCss,
  noteCss,
  proseCss,
  rowCss,
  sectionsCss,
  stackedCellCss,
  subheadingCss,
  subsectionCss,
} from "./styles"
import {
  linkingEmailSentence,
  notificationEmailLabel,
  notificationEmailSentence,
  studentNumberVerificationLabel,
  useCanAdministrateCreditRegistrations,
} from "./teacherCreditRegistrations"
import { useIsAccountLinkingEnabled } from "./useIsAccountLinkingEnabled"

interface Props {
  registration: CourseCreditRegistration
  open: boolean
  onClose: () => void
  /** See `hasOnlyDefaultModule`; left out, the dialog loads the course structure to tell. */
  isCourseWide?: boolean
}

// The one stage where a resend can help: nothing moves until a student number is linked.
const WAITING_FOR_STUDENT_NUMBER = "needs_student_number" as const

const leadCss = css`
  display: grid;
  gap: var(--space-2);
`

// Keeps the reference and its copy button on one line, truncating the id rather than wrapping the
// button away from what it copies; the full value is still reachable in `title`.
const supportReferenceRowCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
`

const supportReferenceValueCss = css`
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
`

// The message is shown to the student exactly as written, line breaks included.
const verdictMessageCss = css`
  white-space: pre-wrap;
`

const CreditRegistrationDetailsDialog: React.FC<Props> = ({
  registration,
  open,
  onClose,
  isCourseWide,
}) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const isAccountLinkingEnabled = useIsAccountLinkingEnabled()
  const canAdministrate = useCanAdministrateCreditRegistrations()
  const detailsQuery = useQuery({
    ...getCreditRegistrationDetailsOptions({
      path: { credit_registration_id: registration.id },
    }),
    enabled: open,
  })

  const studentName = formatUserName(registration) || t("missing-name")
  const structureQuery = useCourseStructure(
    isCourseWide === undefined ? registration.course_id : null,
  )
  const structureModules = structureQuery.data?.modules
  const isCourseOnlyModule =
    isCourseWide ??
    (structureModules !== undefined &&
      hasOnlyDefaultModule(structureModules.map((module) => module.name)))
  // Why this row is where it is: the failure when there is one, otherwise what the stage means.
  const leadSentence =
    registrationErrorTeacherHelp(
      t,
      registration.error_code,
      isCourseOnlyModule,
      registration.sisu_rejection_reasons,
    ) ??
    (registration.student_facing_status === "needs_student_number" && !isAccountLinkingEnabled
      ? t("credit-registration-teacher-explanation-needs-student-number-linking-off")
      : registrationTeacherExplanation(
          t,
          registration.student_facing_status,
          isCourseOnlyModule,
          registration.is_partial_attainment,
        ))
  const verificationLabel = studentNumberVerificationLabel(
    t,
    registration.student_number_verified_via,
  )
  const items = [
    {
      label: t("label-verified-student-number"),
      value: registration.student_number ? (
        <span className={rowCss}>
          <span className={codeValueCss}>{registration.student_number}</span>
          {verificationLabel && <Badge tone={TONE.NEUTRAL}>{verificationLabel}</Badge>}
        </span>
      ) : (
        t("credit-registration-no-student-number-linked")
      ),
    },
  ]
  const verdict = registration.enrolment_verdict
  if (verdict && verdict.kind !== "handled_another_way") {
    items.push({
      label: t("label-credit-registration-enrolment-check"),
      value: (
        <span className={stackedCellCss}>
          <span>{verdictStatusLine(t, verdict.kind, verdict.checked_at, i18n.language)}</span>
          {verdict.wrong_course && (
            <span>
              {t("credit-registration-teacher-verdict-wrong-course", {
                course: verdict.wrong_course,
              })}
            </span>
          )}
          {verdict.message && (
            <span className={verdictMessageCss}>
              {t("credit-registration-teacher-verdict-message", { message: verdict.message })}
            </span>
          )}
        </span>
      ),
    })
  }
  if (registration.is_handled_another_way) {
    items.push({
      label: t("label-credit-registration-enrolment-check"),
      value: t("credit-registration-teacher-handled-another-way"),
    })
  }
  if (registration.enrolment_realisation_name) {
    items.push({
      label: t("label-credit-registration-sisu-course-instance"),
      value: registration.enrolment_realisation_name,
    })
  }
  if (registration.linking_email) {
    items.push({
      label: t("label-credit-registration-linking-email"),
      value: linkingEmailSentence(
        t,
        registration.linking_email.email_send_status,
        registration.linking_email.sent_at,
        registration.linking_email.emailed_to_masked,
        i18n.language,
      ),
    })
  }

  if (registration.notification_email) {
    items.push({
      label: notificationEmailLabel(t, registration.notification_email.kind),
      value: notificationEmailSentence(t, registration.notification_email, i18n.language),
    })
  }

  // The untranslated identifiers support asks for, in one copyable string rather than on every row.
  const supportReference = [
    registration.id,
    registration.state,
    registration.error_code,
    registration.sisu_attainment_id,
  ]
    .filter(Boolean)
    .join(" ")

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={
        isCourseOnlyModule
          ? studentName
          : t("credit-registration-name-and-module", {
              name: studentName,
              module: registration.course_module_name ?? t("default-module"),
            })
      }
    >
      <div className={sectionsCss}>
        <div className={leadCss}>
          <RegistrationStatusHeadline
            state={registrationStatusState(registration.student_facing_status)}
          >
            {registrationStatusTeacherLabel(
              t,
              registration.student_facing_status,
              registration.is_partial_attainment,
            )}
          </RegistrationStatusHeadline>
          <p className={proseCss}>{leadSentence}</p>
        </div>
        <DescriptionList items={items} layout={STACKED} />
        {canAdministrate && (
          <Link href={creditRegistrationItemRoute(registration.id)}>
            {t("link-credit-registration-admin-page")}
          </Link>
        )}
        {isAccountLinkingEnabled &&
          registration.student_facing_status === WAITING_FOR_STUDENT_NUMBER && (
            <ResendLinkingEmailBlock registration={registration} />
          )}
        <RetryCreditRegistrationBlock registration={registration} />
        <EnrolmentRecheckBlock registration={registration} />
        <QueryResult query={detailsQuery}>
          {(details) => (
            <>
              {/* The grade already in Sisu, which is why a better one was turned down. */}
              {details.not_improved_attainment ? (
                <DescriptionList
                  layout={STACKED}
                  items={[
                    {
                      label: t("label-credit-registration-registry-held-grade"),
                      value: registrationGradeLabel(
                        t,
                        details.not_improved_attainment.grade_id,
                        details.not_improved_attainment.grade_scale_id,
                      ),
                    },
                  ]}
                />
              ) : null}
              <div className={subsectionCss}>
                <h3 className={subheadingCss}>{t("credit-registration-heading-timeline")}</h3>
                <Table
                  caption={t("credit-registration-heading-timeline")}
                  rowKey={(event) => event.id}
                  rows={details.events}
                  columns={[
                    {
                      id: COLUMN_ID.when,
                      header: t("label-when"),
                      meta: { nowrap: true },
                      cell: ({ row: { original: event } }) => (
                        <RelativeTime at={event.created_at} absoluteTime={TIME_COMPACT} />
                      ),
                    },
                    {
                      id: COLUMN_ID.event,
                      header: t("label-event"),
                      meta: { grow: true },
                      cell: ({ row: { original: event } }) => {
                        const name = event.to_state
                          ? registrationLedgerStateLabel(t, event.to_state)
                          : eventKindLabel(t, event.kind)
                        return (
                          <span className={stackedCellCss}>
                            <span>{name}</span>
                            {event.message && <span className={noteCss}>{event.message}</span>}
                          </span>
                        )
                      },
                    },
                  ]}
                />
              </div>
            </>
          )}
        </QueryResult>
        <Disclosure variant={PLAIN_DISCLOSURE} title={t("credit-registration-heading-for-support")}>
          <div className={supportReferenceRowCss}>
            <span className={cx(codeValueCss, supportReferenceValueCss)} title={supportReference}>
              {supportReference}
            </span>
            <CopyButton
              value={supportReference}
              label={t("button-text-copy-credit-registration-support-reference")}
            >
              {t("button-text-copy")}
            </CopyButton>
          </div>
        </Disclosure>
      </div>
    </Dialog>
  )
}

export default CreditRegistrationDetailsDialog
