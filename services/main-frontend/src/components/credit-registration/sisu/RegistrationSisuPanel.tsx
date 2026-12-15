"use client"

import { css } from "@emotion/css"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import type {
  AdminCreditRegistrationRow,
  RegistrationSisuSetup,
  SisuVersionSummary,
} from "@/generated/api/types.generated"
import type { DescriptionListItem } from "@/shared-module/components"
import { DescriptionList, Link, RelativeTime } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET, TIME_IN_TITLE } from "../constants"
import { noteCss } from "../styles"
import ProblemList, { type ProblemListItem } from "./ProblemList"
import { relationOf } from "./problemRelation"
import {
  degreeMethodsLabel,
  enrolmentKindLabel,
  isDegreeKind,
  sisuSubjectLabel,
  sisuValidityLabel,
} from "./sisuCopy"
import { LIST_COMPACT, SISU_DOCUMENT } from "./sisuDisplay"
import SisuId from "./SisuId"
import SisuLinks from "./SisuLinks"
import { sisuBlockCss, sisuHeadingCss } from "./sisuStyles"
import {
  courseSisuSetupHref,
  koriDocumentUrl,
  sisuCourseUnitStaffUrl,
  sisuCourseUnitStudentUrl,
  sisuRealisationStaffUrl,
  sisuStudentStaffUrl,
} from "./sisuUrls"

const columnsCss = css`
  display: grid;
  gap: var(--space-5);
  align-items: start;
  @media (min-width: 64rem) {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
`

const blockHeaderCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-2) var(--space-4);
`

const keyValueCss = css`
  font-weight: 500;
`

const qualifiedCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0 var(--space-3);
`

/** The registration fields the panel reads. */
type RegistrationSisuFacts = Pick<
  AdminCreditRegistrationRow,
  | "course_or_target_id"
  | "course_module_name"
  | "selected_enrolment_kind"
  | "selected_enrolment_realisation_id"
  | "sisu_attainment_id"
  | "sisu_person_id"
  | "student_number"
  | "verified_student_number"
>

/** Whether the code has been checked and how many open problems it has. */
const ProblemsHeadingText: React.FC<{ setup: RegistrationSisuSetup; problemCount: number }> = ({
  setup,
  problemCount,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const code = setup.course_code
  if (!setup.check?.checked_at) {
    return <>{t("credit-registration-sisu-not-checked-on", { code })}</>
  }
  if (problemCount === 0) {
    return <>{t("credit-registration-sisu-no-open-problems-on", { code })}</>
  }
  return <>{t("credit-registration-sisu-open-problems-on", { count: problemCount, code })}</>
}

/** The version holding the registration's assessment item, else the one valid today. */
const versionOf = (setup: RegistrationSisuSetup): SisuVersionSummary | undefined =>
  setup.versions.find((version) => version.id === setup.assessment_item_course_unit_id) ??
  setup.versions.find((version) => version.is_current)

/**
 * One registration's place in its course code's Sisu setup: the Sisu ids it rests on with links
 * into Sisu, and the code's open problems ranked by how they bear on it. The registration page and
 * the Needs attention dialog show the same panel.
 */
const RegistrationSisuPanel: React.FC<{
  setup: RegistrationSisuSetup
  registration: RegistrationSisuFacts
}> = ({ setup, registration }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const panelHeadingId = useId()
  const problemsHeadingId = useId()
  const version = versionOf(setup)
  const kind = registration.selected_enrolment_kind
  const studentNumber = registration.verified_student_number ?? registration.student_number
  const realisationId = registration.selected_enrolment_realisation_id

  const studentItems: DescriptionListItem[] = [
    {
      label: t("credit-registration-sisu-enrolment-kind"),
      value: <span className={keyValueCss}>{enrolmentKindLabel(t, kind)}</span>,
    },
    registration.sisu_person_id
      ? {
          label: t("credit-registration-sisu-person"),
          value: (
            <SisuId
              id={registration.sisu_person_id}
              copyLabel={t("credit-registration-sisu-copy-person-id")}
            />
          ),
          aside: <SisuLinks staffUrl={sisuStudentStaffUrl(registration.sisu_person_id)} />,
        }
      : {
          label: t("credit-registration-sisu-person"),
          value: (
            <span className={qualifiedCss}>
              <span>{t("credit-registration-sisu-not-known")}</span>
              {studentNumber && (
                <>
                  <span className={noteCss}>{t("label-student-number")}</span>
                  <SisuId
                    id={studentNumber}
                    copyLabel={t("credit-registration-sisu-copy-student-number")}
                  />
                </>
              )}
            </span>
          ),
        },
    {
      label: t("credit-registration-sisu-attainment"),
      value: registration.sisu_attainment_id ? (
        <SisuId
          id={registration.sisu_attainment_id}
          copyLabel={t("credit-registration-sisu-copy-attainment-id")}
        />
      ) : (
        t("credit-registration-sisu-none-yet")
      ),
    },
  ]

  const courseItems: DescriptionListItem[] = [
    {
      label: t("credit-registration-admin-course-code-label"),
      value: (
        <span className={qualifiedCss}>
          <span className={keyValueCss}>{setup.course_code}</span>
          {registration.course_module_name && (
            <span className={noteCss}>{registration.course_module_name}</span>
          )}
        </span>
      ),
    },
    {
      label: t("credit-registration-sisu-course-unit-version"),
      value: version ? (
        <span className={qualifiedCss}>
          <span>{sisuValidityLabel(t, version.validity)}</span>
          {version.is_current && (
            <span className={noteCss}>{t("credit-registration-sisu-version-current")}</span>
          )}
        </span>
      ) : (
        t("credit-registration-sisu-not-known")
      ),
      aside: version ? (
        <SisuLinks
          staffUrl={sisuCourseUnitStaffUrl(version.id, version.first_curriculum_period_id)}
          studentUrl={sisuCourseUnitStudentUrl(version.id)}
          koriUrl={koriDocumentUrl(SISU_DOCUMENT.courseUnit, version.id)}
        />
      ) : null,
    },
    ...(version
      ? [
          {
            label: t("credit-registration-sisu-degree-methods"),
            value: [
              degreeMethodsLabel(t, version.degree_method_selection),
              kind && !isDegreeKind(kind)
                ? t("credit-registration-sisu-degree-methods-not-for-open-university")
                : null,
            ]
              .filter(Boolean)
              .join(" "),
          },
        ]
      : []),
    {
      label: t("credit-registration-sisu-realisation"),
      value: realisationId ? (
        <SisuId id={realisationId} copyLabel={t("credit-registration-sisu-copy-realisation-id")} />
      ) : (
        t("credit-registration-sisu-not-known")
      ),
      aside: realisationId ? (
        <SisuLinks
          enrollmentsUrl={sisuRealisationStaffUrl(realisationId)}
          koriUrl={koriDocumentUrl(SISU_DOCUMENT.realisation, realisationId)}
        />
      ) : null,
    },
    {
      label: t("credit-registration-sisu-assessment-item"),
      value: setup.assessment_item_id ? (
        <SisuId
          id={setup.assessment_item_id}
          copyLabel={t("credit-registration-sisu-copy-assessment-item-id")}
        />
      ) : (
        t("credit-registration-sisu-not-known")
      ),
      aside: setup.assessment_item_id ? (
        <SisuLinks
          koriUrl={koriDocumentUrl(SISU_DOCUMENT.assessmentItem, setup.assessment_item_id)}
        />
      ) : null,
    },
  ]

  const syncItems: DescriptionListItem[] = [
    {
      label: t("credit-registration-sisu-last-checked"),
      value: setup.check?.checked_at ? (
        <RelativeTime at={setup.check.checked_at} absoluteTime={TIME_IN_TITLE} />
      ) : (
        t("credit-registration-sisu-not-checked")
      ),
    },
  ]

  const courseHref = (checkId?: string) =>
    courseSisuSetupHref(registration.course_or_target_id, setup.course_code, checkId)
  // One row per check; a check can find several subjects, and one explains it enough here.
  const findingPerCheck = [
    ...new Map(setup.findings.map((finding) => [finding.check_id, finding])).values(),
  ]
  const problems: ProblemListItem[] = findingPerCheck.map((finding) => ({
    checkId: finding.check_id,
    spec: finding.spec,
    since: finding.first_seen_at,
    subject: sisuSubjectLabel(
      t,
      {
        subjectKind: finding.spec.subject_kind,
        subjectId: finding.subject_id,
        subjectValidity: finding.subject_validity,
      },
      registration.course_module_name,
    ),
    relation: relationOf(finding),
    detailsHref: courseHref(finding.check_id),
  }))

  return (
    <div className={columnsCss}>
      <section className={sisuBlockCss} aria-labelledby={panelHeadingId}>
        <h3 id={panelHeadingId} className={sisuHeadingCss}>
          {t("credit-registration-sisu-this-registration")}
        </h3>
        <DescriptionList
          size={LIST_COMPACT}
          sectionHeadingLevel={4}
          sections={[
            { label: t("credit-registration-sisu-section-student"), items: studentItems },
            { label: t("credit-registration-sisu-section-course"), items: courseItems },
            { label: t("credit-registration-sisu-section-sync"), items: syncItems },
          ]}
        />
      </section>
      <section className={sisuBlockCss} aria-labelledby={problemsHeadingId}>
        <div className={blockHeaderCss}>
          <h3 id={problemsHeadingId} className={sisuHeadingCss}>
            <ProblemsHeadingText setup={setup} problemCount={problems.length} />
          </h3>
          <Link href={courseHref()} appearance={LINK_QUIET} prefetch={false}>
            {t("credit-registration-sisu-all-checks")}
          </Link>
        </div>
        {problems.length > 0 && <ProblemList items={problems} labelledBy={problemsHeadingId} />}
      </section>
    </div>
  )
}

export default RegistrationSisuPanel
