"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { ArrowLeft } from "@vectopus/atlas-icons-react"
import { useParams } from "next/navigation"
import React from "react"
import { useTranslation } from "react-i18next"

import { CardHeading } from "@/components/credit-registration/CardHeading"
import {
  CREDIT_REGISTRATION_NS,
  QUIET_REFRESH,
  TIME_DATE,
  TONE,
} from "@/components/credit-registration/constants"
import {
  moocfiCompletionStatusCopy,
  registrationStatusLabel,
} from "@/components/credit-registration/creditRegistrationCopy"
import CreditRegistrationStatus from "@/components/credit-registration/CreditRegistrationStatus"
import {
  moocfiCertificateOffer,
  moocfiSubject,
} from "@/components/credit-registration/creditRegistrationSubject"
import type { CreditCourse } from "@/components/credit-registration/stepper/stepperView"
import { useIsBefore } from "@/components/credit-registration/useIsBefore"
import { narrowPageCss } from "@/components/layout/pageShell"
import { getMyMoocfiCreditRegistrationsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type {
  MoocfiCompletionRegistration,
  MoocfiCompletionStatus,
  MoocfiCreditUnitRegistration,
  StudentFacingCreditRegistrationStatus,
} from "@/generated/api/types.generated"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import useQueryParameter from "@/shared-module/common/hooks/useQueryParameter"
import { moocfiCompletionRegistrationRoute } from "@/shared-module/common/utils/routes"
import { dateToString } from "@/shared-module/common/utils/time"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Card,
  Stack,
  Infobox,
  Link,
  QueryResult,
  RelativeTime,
  DividedList,
  sectionHeadingCss,
  metaCss,
  subheadingCss,
  stackClassName,
} from "@/shared-module/components"

const BACK_ARROW_SIZE = 16

const backLinkCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
`

const completionRowCss = css`
  display: grid;
  gap: var(--space-2);

  p {
    margin: 0;
  }

  /* DividedList spaces rows for tables; a row here holds a paragraph. */
  && {
    padding-block: var(--space-4-5);
  }

  &&:first-of-type {
    padding-top: 0;
  }

  &&:last-of-type {
    padding-bottom: 0;
  }
`

/** The pipeline takes up a stored completion within minutes, so until then it reads as under way. */
const STATUS_BEFORE_REGISTRATION: StudentFacingCreditRegistrationStatus = "sending"

const NO_CREDITS: MoocfiCompletionStatus = "not_eligible"

/** Every fetch reads mooc.fi, so it refetches only on a reload or a new visit. */
const QUERY_OPTIONS = { refetchOnWindowFocus: false, staleTime: Infinity } as const

/** Picks the one completion whose stepper the page shows, so its `step` param is unambiguous. */
const COMPLETION_PARAM = "completion"

type RegisteringUnit = MoocfiCreditUnitRegistration & { external_completion_id: string }

/** The completion's courses that courses registers, lowest minimum tier first. */
const registeringUnitsOf = (completion: MoocfiCompletionRegistration): RegisteringUnit[] =>
  completion.credit_units.filter(
    (unit): unit is RegisteringUnit =>
      unit.status === "registering_on_courses" && Boolean(unit.external_completion_id),
  )

const isRegistering = (completion: MoocfiCompletionRegistration): boolean =>
  registeringUnitsOf(completion).length > 0

/** What the completion's courses are worth together; `null` when it earns none. */
const ectsCreditsOf = (units: readonly MoocfiCreditUnitRegistration[]): number | null =>
  units.length === 0 ? null : units.reduce((sum, unit) => sum + unit.credit_unit.ects_credits, 0)

/** The status card for a completion courses does not register, taken from its first course. */
const notRegisteringStatusOf = (completion: MoocfiCompletionRegistration) =>
  completion.credit_units[0]?.status ?? NO_CREDITS

const MoocfiCompletionRegistrationPage: React.FC = () => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const { moocfiCourseId } = useParams<{ moocfiCourseId: string }>()
  const requestedCompletionId = useQueryParameter(COMPLETION_PARAM)
  const query = useQuery({
    ...getMyMoocfiCreditRegistrationsOptions({
      path: { moocfi_course_id: moocfiCourseId },
      query: { ui_language: i18n.language },
    }),
    ...QUERY_OPTIONS,
  })

  const courseName = query.data?.course_name
  usePageTitle(
    courseName
      ? t("page-title-credit-registration-for-course", { course: courseName })
      : t("heading-credit-registration"),
  )

  return (
    <div className={narrowPageCss}>
      <QueryResult
        query={query}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={stackClassName("xl")}
      >
        {(data) => (
          <>
            {data.moocfi_course_url ? (
              <div>
                <Link href={data.moocfi_course_url} className={backLinkCss}>
                  <ArrowLeft size={BACK_ARROW_SIZE} aria-hidden="true" />
                  {t("credit-registration-back-to-moocfi")}
                </Link>
              </div>
            ) : null}
            {data.is_up_to_date ? null : (
              <Infobox tone={TONE.WARNING}>{t("credit-registration-moocfi-may-be-stale")}</Infobox>
            )}
            {data.completions.length === 0 ? (
              <StatusCard
                courseName={data.course_name}
                ectsCredits={null}
                signedInEmail={data.signed_in_email}
                heading={t("credit-registration-moocfi-nothing-found-heading")}
                body={t("credit-registration-moocfi-nothing-found")}
              />
            ) : (
              <Completions
                completions={data.completions}
                courseName={data.course_name}
                signedInEmail={data.signed_in_email}
                moocfiCourseId={moocfiCourseId}
                requestedCompletionId={requestedCompletionId}
              />
            )}
          </>
        )}
      </QueryResult>
    </div>
  )
}

/**
 * The chosen completion's stepper, or every completion to choose from. The usual student has one
 * completion registering, which is chosen for them.
 */
const Completions: React.FC<{
  completions: MoocfiCompletionRegistration[]
  courseName: string | null | undefined
  signedInEmail: string
  moocfiCourseId: string
  requestedCompletionId: string
}> = ({ completions, courseName, signedInEmail, moocfiCourseId, requestedCompletionId }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const registering = completions.filter((completion) => isRegistering(completion))
  const requested = completions.find(
    (completion) =>
      completion.moocfi_completion_id === requestedCompletionId && isRegistering(completion),
  )
  const chosen = requested ?? (registering.length === 1 ? registering[0] : undefined)
  const pageRoute = moocfiCompletionRegistrationRoute(moocfiCourseId)

  if (chosen) {
    return (
      <>
        {requested && completions.length > 1 ? (
          <div>
            <Link href={pageRoute} className={backLinkCss}>
              <ArrowLeft size={BACK_ARROW_SIZE} aria-hidden="true" />
              {t("credit-registration-moocfi-all-completions")}
            </Link>
          </div>
        ) : null}
        <MoocfiCompletion
          completion={chosen}
          courseName={courseName}
          signedInEmail={signedInEmail}
        />
      </>
    )
  }
  if (completions.length === 1 && completions[0]) {
    return (
      <MoocfiCompletion
        completion={completions[0]}
        courseName={courseName}
        signedInEmail={signedInEmail}
      />
    )
  }
  return (
    <Card
      as="article"
      variant="emphasized"
      bodyLayout="banded"
      header={
        <CardHeading
          courseName={courseName ?? ""}
          moduleName={null}
          ectsCredits={null}
          signedInEmail={signedInEmail}
        />
      }
    >
      <Stack as="section" gap="lg">
        {registering.length > 1 ? <p>{t("credit-registration-moocfi-choose-completion")}</p> : null}
        <DividedList>
          {completions.map((completion) => (
            <CompletionRow
              key={completion.moocfi_completion_id}
              completion={completion}
              courseName={courseName}
              href={
                isRegistering(completion)
                  ? `${pageRoute}?${COMPLETION_PARAM}=${completion.moocfi_completion_id}`
                  : null
              }
            />
          ))}
        </DividedList>
      </Stack>
    </Card>
  )
}

/** One completion in the list to choose from: where it stands, and a link to its stepper. */
const CompletionRow: React.FC<{
  completion: MoocfiCompletionRegistration
  courseName: string | null | undefined
  href: string | null
}> = ({ completion, courseName, href }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const units = completion.credit_units
  const unitNames = units.map((unit) => unit.credit_unit.name).filter((name) => name !== courseName)
  const ectsCredits = ectsCreditsOf(units)
  const copy = href ? null : moocfiCompletionStatusCopy(t, notRegisteringStatusOf(completion))
  const isBeforeRegistrationStart = useIsBefore(completion.registration_starts_at)
  return (
    <li className={completionRowCss}>
      <h2 className={subheadingCss}>
        {copy
          ? copy.heading
          : registrationStatusLabel(
              t,
              completion.student_facing_status ?? STATUS_BEFORE_REGISTRATION,
            )}
      </h2>
      <p className={metaCss}>
        {t("label-completed")}{" "}
        <RelativeTime at={completion.completion_date} absoluteTime={TIME_DATE} />
      </p>
      {unitNames.map((name) => (
        <p key={name} className={metaCss}>
          {name}
        </p>
      ))}
      {ectsCredits !== null ? (
        <p className={metaCss}>{t("credits-n-ects", { count: ectsCredits, n: ectsCredits })}</p>
      ) : null}
      {copy ? <p>{copy.body}</p> : null}
      {isBeforeRegistrationStart &&
      completion.registration_starts_at &&
      !completion.student_facing_status ? (
        <p>
          {t("credit-registration-registration-starts-on", {
            date: dateToString(completion.registration_starts_at),
          })}
        </p>
      ) : null}
      {href ? (
        <div>
          <Link href={href}>{t("credit-registration-moocfi-show-registration")}</Link>
        </div>
      ) : null}
    </li>
  )
}

const MoocfiCompletion: React.FC<{
  completion: MoocfiCompletionRegistration
  courseName: string | null | undefined
  signedInEmail: string
}> = ({ completion, courseName, signedInEmail }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [firstUnit, ...laterUnits] = registeringUnitsOf(completion)

  if (firstUnit) {
    return (
      <CreditRegistrationStatus
        subject={moocfiSubject(completion.moocfi_completion_id)}
        courseName={courseName ?? ""}
        moduleName={null}
        courses={[creditCourseOf(firstUnit), ...laterUnits.map((unit) => creditCourseOf(unit))]}
        statusBeforeRegistration={STATUS_BEFORE_REGISTRATION}
        registrationStartsAt={completion.registration_starts_at}
        certificate={moocfiCertificateOffer(
          completion.moocfi_completion_id,
          completion.offers_certificate,
          completion.credit_justification,
        )}
        signedInEmail={signedInEmail}
      />
    )
  }
  const [onlyUnit] = completion.credit_units
  const copy = moocfiCompletionStatusCopy(t, notRegisteringStatusOf(completion))
  return (
    <StatusCard
      courseName={
        completion.credit_units.length === 1 && onlyUnit ? onlyUnit.credit_unit.name : courseName
      }
      ectsCredits={ectsCreditsOf(completion.credit_units)}
      signedInEmail={signedInEmail}
      heading={copy.heading}
      body={copy.body}
      completionDate={completion.completion_date}
    />
  )
}

/** A registering course of the completion, for the stepper. */
const creditCourseOf = (unit: RegisteringUnit): CreditCourse => ({
  key: unit.external_completion_id,
  name: unit.credit_unit.name,
  uhCourseCode: unit.credit_unit.uh_course_code,
  ectsCredits: unit.credit_unit.ects_credits,
  enrolmentLink: unit.credit_unit.enrolment_link,
  prerequisiteName: unit.prerequisite_name ?? null,
})

/** A completion courses does not register, in the same card the stepper uses. */
const StatusCard: React.FC<{
  courseName: string | null | undefined
  ectsCredits: number | null | undefined
  signedInEmail: string
  heading: string
  body: string
  completionDate?: string
}> = ({ courseName, ectsCredits, signedInEmail, heading, body, completionDate }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <Card
      as="article"
      variant="emphasized"
      bodyLayout="banded"
      header={
        <CardHeading
          courseName={courseName ?? ""}
          moduleName={null}
          ectsCredits={ectsCredits}
          signedInEmail={signedInEmail}
        />
      }
    >
      <Stack as="section" gap="lg">
        <h2 className={sectionHeadingCss}>{heading}</h2>
        <p>{body}</p>
        {completionDate ? (
          <p className={metaCss}>
            {t("label-completed")} <RelativeTime at={completionDate} absoluteTime={TIME_DATE} />
          </p>
        ) : null}
      </Stack>
    </Card>
  )
}

export default withErrorBoundary(withSignedIn(MoocfiCompletionRegistrationPage))
