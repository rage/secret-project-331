"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import type { DescriptionListItem } from "@/shared-module/components"
import { DescriptionList } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS } from "../constants"
import { EmailAddress } from "../EmailAddress"
import { useSisuCodeSetup } from "../sisu/sisuHooks"
import SisuLinks from "../sisu/SisuLinks"
import {
  courseUnitVersionUrls,
  currentSisuVersion,
  sisuRealisationStaffUrl,
  studiesServiceRealisationUrl,
} from "../sisu/sisuUrls"
import { ZonedTimestamp } from "../ZonedTimestamp"

const factsCss = css`
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(20rem, 1fr));
  gap: var(--space-3) var(--space-6);
  align-items: start;
`

/** Where a row's course code and realisation can be looked at in Sisu; a missing one is `null`. */
export interface CourseSisuUrls {
  courseUnitStaff: string | null
  courseUnitStudent: string | null
  enrollments: string | null
  studiesService: string | null
}

/**
 * The Sisu links for a row's course: its course unit from the code's stored Sisu setup, and the
 * realisation the student enrolled on.
 */
export const useCourseSisuUrls = (item: CreditRegistrationAttentionItem): CourseSisuUrls => {
  const { i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const setup = useSisuCodeSetup(item.uh_course_code ?? "", Boolean(item.uh_course_code))
  const version = currentSisuVersion(setup.data?.versions ?? [])
  const versionUrls = version ? courseUnitVersionUrls(version) : null
  const realisationId = item.selected_enrolment_realisation_id
  return {
    courseUnitStaff: versionUrls?.staffUrl ?? null,
    courseUnitStudent: versionUrls?.studentUrl ?? null,
    enrollments: realisationId ? sisuRealisationStaffUrl(realisationId) : null,
    studiesService: realisationId
      ? studiesServiceRealisationUrl(realisationId, i18n.language)
      : null,
  }
}

/** Who and what a "Look into this" dialog is about, with the course's Sisu links. */
const AttentionContextFacts: React.FC<{
  item: CreditRegistrationAttentionItem
  urls: CourseSisuUrls
}> = ({ item, urls }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const code = item.uh_course_code
  const realisationId = item.selected_enrolment_realisation_id
  const name = formatUserName(item)
  const personFacts: DescriptionListItem[] = [
    ...(name ? [{ label: t("label-name"), value: name }] : []),
    {
      label: t("credit-registration-admin-column-account"),
      value: item.email ? (
        <EmailAddress address={item.email} />
      ) : (
        t("credit-registration-admin-linking-candidate-no-address")
      ),
    },
    { label: t("label-course"), value: item.course_name },
    ...(item.pressed_at
      ? [
          {
            label: t("credit-registration-look-into-pressed-enrolled"),
            value: <ZonedTimestamp at={item.pressed_at} />,
          },
        ]
      : []),
  ]
  const courseFacts: DescriptionListItem[] = [
    ...(code
      ? [
          {
            label: t("credit-registration-look-into-course-unit"),
            value: code,
            aside: (
              <SisuLinks
                staffUrl={urls.courseUnitStaff}
                studentUrl={urls.courseUnitStudent}
                subject={code}
              />
            ),
          },
        ]
      : []),
    ...(realisationId
      ? [
          {
            label: t("credit-registration-look-into-realisation"),
            value: realisationId,
            aside: (
              <SisuLinks
                enrollmentsUrl={urls.enrollments}
                studiesServiceUrl={urls.studiesService}
                subject={code ?? realisationId}
              />
            ),
          },
        ]
      : []),
  ]
  return (
    <div className={factsCss}>
      <DescriptionList items={personFacts} />
      {courseFacts.length > 0 && <DescriptionList items={courseFacts} />}
    </div>
  )
}

export default AttentionContextFacts
