"use client"

import React from "react"
import { Trans, useTranslation } from "react-i18next"

import type { MyCreditRegistration } from "@/generated/api/types.generated"
import { userSettingsStudentNumberRoute } from "@/shared-module/common/utils/routes"
import { dateToString } from "@/shared-module/common/utils/time"
import { TransLink } from "@/shared-module/components"
import { httpsUrlOrNull } from "@/utils/httpsUrl"

import { CREDIT_REGISTRATION_NS, SISU_URL } from "./constants"
import {
  myRegistrationExplanation,
  registrationErrorHelp,
  registrationExplanation,
  registrationStatusState,
} from "./creditRegistrationCopy"
import { LinkingEmailLine, NotificationEmailLine, sentLinkingEmail } from "./EmailStatusLine"
import { failureActions } from "./registrationFailures"
import { codeValueCss, stepsCss, subsectionCss } from "./styles"
import { useIsAccountLinkingEnabled } from "./useIsAccountLinkingEnabled"

const sisuLink = <TransLink href={SISU_URL} target="_blank" rel="noopener noreferrer" />
const studentNumberSettingsLink = <TransLink href={userSettingsStudentNumberRoute()} />
const studentNumberValue = <span className={codeValueCss} />

const PERSON_NOT_FOUND = "person_not_found"
// Its own explanation already covers who acts and what happens next; appending the generic
// "nothing to do" sentence here would repeat "we are looking into it" and contradict it.
const MISREGISTERED = "misregistered"

/** The sentence, or the steps, that the state itself wants said. */
const MainExplanation: React.FC<{ registration: MyCreditRegistration }> = ({ registration }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const isAccountLinkingEnabled = useIsAccountLinkingEnabled()
  const status = registration.student_facing_status

  // The general sentence sends the student to support; this one was canceled on purpose.
  if (registration.is_handled_another_way) {
    return <p>{t("credit-registration-handled-another-way-line")}</p>
  }

  if (status === "needs_student_number" && registration.is_student_number_on_other_account) {
    return <p>{t("credit-registration-student-number-on-other-account")}</p>
  }

  if (status === "needs_student_number") {
    const sent = sentLinkingEmail(registration.linking_email)
    if (!sent) {
      return (
        <>
          <p>
            {isAccountLinkingEnabled
              ? registrationExplanation(t, status)
              : t("credit-registration-explanation-needs-student-number-staff-links-it")}
          </p>
          <LinkingEmailLine linkingEmail={registration.linking_email} />
        </>
      )
    }
    return (
      <>
        <ol className={stepsCss}>
          <li>
            {t("credit-registration-student-number-step-open-the-emailed-link", {
              email: sent.emailMasked,
              date: dateToString(sent.sentAt),
            })}
          </li>
          <li>{t("credit-registration-student-number-step-stay-logged-in")}</li>
        </ol>
        <p>{t("credit-registration-student-number-after-confirming")}</p>
      </>
    )
  }

  // The generic sentence names no number, so the wrong-number case cannot be checked from it.
  if (registration.error_code === PERSON_NOT_FOUND && registration.student_number) {
    return (
      <p>
        <Trans
          t={t}
          i18nKey="credit-registration-error-person-not-found-with-number"
          values={{ studentNumber: registration.student_number }}
          components={{
            number: studentNumberValue,
            settingsLink: studentNumberSettingsLink,
          }}
        />
      </p>
    )
  }

  const errorHelp = registrationErrorHelp(t, registration.error_code)
  if (errorHelp) {
    return <p>{errorHelp}</p>
  }
  if (status === "registered") {
    return (
      <p>
        <Trans
          t={t}
          i18nKey={
            registration.is_partial_attainment
              ? "credit-registration-explanation-registered-as-partial-attainment"
              : "credit-registration-explanation-registered"
          }
          components={{ sisuLink }}
        />
      </p>
    )
  }
  return <p>{myRegistrationExplanation(t, registration)}</p>
}

export interface StudentRegistrationExplanationProps {
  registration: MyCreditRegistration
}

/**
 * What one registration's state means to the student it belongs to, and what happens next.
 *
 * The one place that answers it, so the hub and the status page cannot come to explain a state
 * differently. Pair it with `useStudentRegistrationActions`, which offers the matching levers.
 */
export const StudentRegistrationExplanation: React.FC<StudentRegistrationExplanationProps> = ({
  registration,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const status = registration.student_facing_status
  const state = registrationStatusState(status)
  const isNobodyElsesToFix =
    state === "failed" &&
    registration.error_code !== MISREGISTERED &&
    failureActions(registration.error_code, "student").primary === null

  return (
    <div className={subsectionCss}>
      <MainExplanation registration={registration} />
      {/* Otherwise raising a grade and seeing "registered" unchanged reads as a lost submission. */}
      {registration.registry_already_held_equal_or_better ? (
        <p>{t("credit-registration-explanation-not-improved")}</p>
      ) : null}
      {isNobodyElsesToFix ? <p>{t("credit-registration-failed-not-yours-to-fix")}</p> : null}
      {status === "needs_enrolment" && !httpsUrlOrNull(registration.enrolment_link) ? (
        <p>{t("credit-registration-no-enrolment-link-available")}</p>
      ) : null}
      <NotificationEmailLine notificationEmail={registration.notification_email} />
    </div>
  )
}
