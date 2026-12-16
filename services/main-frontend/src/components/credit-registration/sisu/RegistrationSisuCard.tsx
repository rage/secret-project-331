"use client"

import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import type {
  AdminCreditRegistrationDetails,
  RegistrationSisuSetup,
} from "@/generated/api/types.generated"
import { Link, SectionCard } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET } from "../constants"
import { noteCss } from "../styles"
import RegistrationSisuPanel from "./RegistrationSisuPanel"
import { sisuCauseText } from "./sisuCopy"
import { courseSisuSetupHref } from "./sisuUrls"

/** The id of the Sisu card on the registration page, for the timeline's cause link. */
export const REGISTRATION_SISU_ANCHOR = "sisu"

/** The registration page's Sisu card: the shared panel under the stuck row's likely cause. */
const RegistrationSisuCard: React.FC<{
  details: AdminCreditRegistrationDetails
  setup: RegistrationSisuSetup
}> = ({ details, setup }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const cause = details.attention?.sisu_cause
  return (
    <SectionCard
      id={REGISTRATION_SISU_ANCHOR}
      title={t("credit-registration-sisu-card-title")}
      titleId={headingId}
      titleAside={cause ? <span className={noteCss}>{sisuCauseText(t, cause)}</span> : null}
      actions={
        <Link
          href={courseSisuSetupHref(details.registration.course_or_target_id, setup.course_code)}
          appearance={LINK_QUIET}
          prefetch={false}
        >
          {t("credit-registration-sisu-setup-for", { code: setup.course_code })}
        </Link>
      }
    >
      <RegistrationSisuPanel setup={setup} registration={details.registration} />
    </SectionCard>
  )
}

export default RegistrationSisuCard
