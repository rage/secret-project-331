"use client"

import React, { useId, useState } from "react"
import { useTranslation } from "react-i18next"

import { adminTransitionCreditRegistration } from "@/generated/api/sdk.generated"
import type {
  AdminCreditRegistrationRow,
  CreditRegistrationVerdict,
} from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import {
  Button,
  ConfirmDialog,
  Infobox,
  SectionCard,
  Table,
  metaCss,
  proseCss,
} from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import { APPLIED, CREDIT_REGISTRATION_NS, TABLE_STACK, TONE } from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import { verdictStatusLine } from "../enrolmentVerdictCopy"
import { refusalSentence } from "../resubmissionRefusal"
import { stackedCellCss } from "../styles"
import { useActionResult } from "../useActionResult"
import { ZonedTimestamp } from "../ZonedTimestamp"
import { useInvalidateAttentionItems } from "./adminCreditRegistrationHooks"

const WITHDRAW_VERDICT = { kind: "withdraw_enrolment_verdict" } as const

/** How a verdict ended, or that it stands. */
const verdictEnding = (
  t: CreditRegistrationTFunction,
  verdict: CreditRegistrationVerdict,
): React.ReactNode => {
  if (verdict.withdrawn_at) {
    return (
      <>
        {t("credit-registration-admin-verdict-withdrawn")}{" "}
        <ZonedTimestamp at={verdict.withdrawn_at} />
      </>
    )
  }
  if (verdict.cleared_at) {
    return (
      <>
        {t("credit-registration-admin-verdict-cleared")} <ZonedTimestamp at={verdict.cleared_at} />
      </>
    )
  }
  return t("credit-registration-admin-verdict-standing")
}

/** The standing verdict with its withdraw action, then every verdict on the registration. */
const EnrolmentVerdictsSection: React.FC<{
  registration: AdminCreditRegistrationRow
  /** Newest first, as the details carry them. */
  verdicts: readonly CreditRegistrationVerdict[]
}> = ({ registration, verdicts }) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const invalidate = useInvalidateAttentionItems({
    registrationId: registration.id,
    shouldRefreshActionLog: true,
  })
  const [isConfirmOpen, setIsConfirmOpen] = useState(false)
  const standing = registration.enrolment_verdict ?? null
  const { result, mutation } = useActionResult(
    () =>
      adminTransitionCreditRegistration({
        path: { credit_registration_id: registration.id },
        body: { action: WITHDRAW_VERDICT },
      }),
    () => invalidate().then(() => undefined),
  )

  if (verdicts.length === 0) {
    return null
  }
  return (
    <SectionCard
      title={t("credit-registration-admin-heading-enrolment-checks")}
      titleId={headingId}
    >
      {standing && (
        <div className={stackedCellCss}>
          <p className={proseCss}>
            {verdictStatusLine(t, standing.kind, standing.created_at, i18n.language)}
          </p>
          {standing.message && (
            <p className={proseCss}>
              {t("credit-registration-admin-verdict-message", { message: standing.message })}
            </p>
          )}
          <p className={metaCss}>{t("credit-registration-admin-withdraw-verdict-note")}</p>
          <div>
            <Button
              variant="secondary"
              size="medium"
              isLoading={mutation.isPending}
              onClick={() => setIsConfirmOpen(true)}
            >
              {t("credit-registration-admin-target-withdraw-verdict")}
            </Button>
          </div>
        </div>
      )}
      {result && (
        <Infobox tone={result.outcome === APPLIED ? TONE.SUCCESS : TONE.WARNING} announce>
          {result.outcome === APPLIED
            ? t("credit-registration-admin-verdict-withdrawn-result")
            : refusalSentence(t, result.refusal)}
        </Infobox>
      )}
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(verdict) => verdict.id}
        rows={[...verdicts]}
        columns={[
          {
            id: COLUMN_ID.when,
            header: t("label-when"),
            meta: { nowrap: true },
            cell: ({ row: { original: verdict } }) => <ZonedTimestamp at={verdict.created_at} />,
          },
          {
            id: COLUMN_ID.event,
            header: t("credit-registration-admin-column-verdict"),
            meta: { grow: 2, minWidth: "14rem" },
            cell: ({ row: { original: verdict } }) => (
              <span className={stackedCellCss}>
                <span>{verdictStatusLine(t, verdict.kind, verdict.created_at, i18n.language)}</span>
                {verdict.wrong_course && (
                  <span className={metaCss}>
                    {t("credit-registration-admin-verdict-wrong-course", {
                      course: verdict.wrong_course,
                    })}
                  </span>
                )}
                {verdict.message && (
                  <span className={metaCss}>
                    {t("credit-registration-admin-verdict-message", { message: verdict.message })}
                  </span>
                )}
                <span className={metaCss}>
                  {verdict.email_delivery_id
                    ? t("credit-registration-admin-verdict-emailed")
                    : t("credit-registration-admin-verdict-not-emailed")}
                </span>
              </span>
            ),
          },
          {
            id: COLUMN_ID.actor,
            header: t("credit-registration-admin-column-recorded-by"),
            meta: { minWidth: "8rem" },
            cell: ({ row: { original: verdict } }) =>
              formatUserName({
                first_name: verdict.recorded_by_first_name,
                last_name: verdict.recorded_by_last_name,
              }) || verdict.recorded_by_user_id,
          },
          {
            id: COLUMN_ID.status,
            header: t("label-status"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: verdict } }) => verdictEnding(t, verdict),
          },
        ]}
      />
      <ConfirmDialog
        open={isConfirmOpen}
        onClose={() => setIsConfirmOpen(false)}
        title={t("credit-registration-admin-withdraw-verdict-title")}
        description={t("credit-registration-admin-withdraw-verdict-description")}
        confirmLabel={t("credit-registration-admin-target-withdraw-verdict")}
        onConfirm={() => {
          setIsConfirmOpen(false)
          mutation.mutate()
        }}
      />
    </SectionCard>
  )
}

export default EnrolmentVerdictsSection
