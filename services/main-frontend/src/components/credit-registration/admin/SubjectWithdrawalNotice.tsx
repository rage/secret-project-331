"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import type { SubjectWithdrawal } from "@/generated/api/types.generated"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import { Infobox, Link } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, TONE } from "../constants"
import { withdrawalReasonSentence } from "./subjectWithdrawal"

/** The reason first, then where on the page the row is cancelled. */
const SubjectWithdrawalNotice: React.FC<{
  withdrawal: SubjectWithdrawal
  /** "Look into this" is offered beside the notice; otherwise the Actions section cancels. */
  isLookIntoOffered: boolean
}> = ({ withdrawal, isLookIntoOffered }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const equivalentId = withdrawal.registered_equivalent_credit_registration_id
  return (
    <Infobox tone={TONE.WARNING}>
      {withdrawalReasonSentence(t, withdrawal)}{" "}
      {isLookIntoOffered
        ? t("credit-registration-withdrawal-cancel-with-look-into")
        : t("credit-registration-withdrawal-cancel-in-actions")}
      {equivalentId && (
        <>
          {" "}
          <Link href={creditRegistrationItemRoute(equivalentId)} prefetch={false}>
            {t("credit-registration-withdrawal-open-equivalent")}
          </Link>
        </>
      )}
    </Infobox>
  )
}

export default SubjectWithdrawalNotice
