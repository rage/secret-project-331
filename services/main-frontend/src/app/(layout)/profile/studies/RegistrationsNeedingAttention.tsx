"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import {
  CREDIT_REGISTRATION_NS,
  STATE_ACTION_NEEDED,
  STATE_FAILED,
  TIME_DATE,
} from "@/components/credit-registration/constants"
import {
  registrationStatusLabel,
  registrationStatusState,
} from "@/components/credit-registration/creditRegistrationCopy"
import { registrationStatusPageRoute } from "@/components/credit-registration/creditRegistrationSubject"
import type { RegistrationStatusState } from "@/components/credit-registration/registrationStatus/registrationStatusState"
import RegistrationStatusCard from "@/components/credit-registration/RegistrationStatusCard"
import { getMyCreditRegistrationsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { MyCreditRegistration } from "@/generated/api/types.generated"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Card,
  QueryResult,
  RelativeTime,
  Stack,
  sectionHeadingCss,
  metaCss,
  stackClassName,
} from "@/shared-module/components"

const DETAILS_ACTION_KEY = "details"

/**
 * The registrations a student is being asked to do something about, and the ones that did not go
 * through, under headings that say which is which — a student told a failure needs their attention
 * looks for a lever that is not there.
 *
 * Everything simply on its way lives beside the course further down the page. Renders nothing when
 * there is nothing to show: a heading over "nothing needs your attention" tells a student nothing
 * the course list below does not.
 *
 * A card only says that something is needed and links to the registration's page: a summary here
 * cannot tell a student who has not enrolled from one waiting for a linking email.
 */
const RegistrationsNeedingAttention: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const query = useQuery({ ...getMyCreditRegistrationsOptions() })

  return (
    <QueryResult query={query} treatEmptyAsData contentClassName={stackClassName("xl")}>
      {(registrations) => {
        const live = registrations.filter((registration) => !registration.superseded)
        const inState = (state: RegistrationStatusState) =>
          live.filter(
            (registration) => registrationStatusState(registration.student_facing_status) === state,
          )
        const actionNeeded = inState(STATE_ACTION_NEEDED)
        const failed = inState(STATE_FAILED)
        if (actionNeeded.length === 0 && failed.length === 0) {
          return null
        }
        return (
          <>
            <AttentionSection
              heading={t("heading-something-you-need-to-do")}
              registrations={actionNeeded}
            />
            <AttentionSection
              heading={t("heading-credits-that-did-not-go-through")}
              registrations={failed}
            />
          </>
        )
      }}
    </QueryResult>
  )
}

const AttentionSection: React.FC<{
  heading: string
  registrations: MyCreditRegistration[]
}> = ({ heading, registrations }) =>
  registrations.length === 0 ? null : (
    <Stack as="section">
      <h2 className={sectionHeadingCss}>{heading}</h2>
      {registrations.map((registration) => (
        <AttentionCard key={registration.id} registration={registration} />
      ))}
    </Stack>
  )

const AttentionCard: React.FC<{ registration: MyCreditRegistration }> = ({ registration }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const status = registration.student_facing_status
  const state = registrationStatusState(status)
  const [explanation, detailsLabel] =
    state === STATE_FAILED
      ? [t("credit-registration-attention-failed"), t("link-text-see-what-happened")]
      : [t("credit-registration-attention-action-needed"), t("link-text-what-to-do")]

  const subject = registration.course_module_name
    ? t("credit-registration-course-and-module", {
        course: registration.course_name,
        module: registration.course_module_name,
      })
    : registration.course_name
  const statusPageRoute = registrationStatusPageRoute(registration)

  return (
    <Card variant="compact">
      <RegistrationStatusCard
        state={state}
        headline={registrationStatusLabel(t, status)}
        subject={subject}
        explanation={<p>{explanation}</p>}
        primaryAction={
          statusPageRoute
            ? { key: DETAILS_ACTION_KEY, label: detailsLabel, href: statusPageRoute }
            : null
        }
        meta={
          <p className={metaCss}>
            {t("label-completed")}{" "}
            <RelativeTime at={registration.completion_date} absoluteTime={TIME_DATE} />
          </p>
        }
      />
    </Card>
  )
}

export default withErrorBoundary(RegistrationsNeedingAttention)
