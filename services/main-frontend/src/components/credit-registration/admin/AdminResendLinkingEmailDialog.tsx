"use client"

import { useQueryClient } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { EmailAddress } from "@/components/credit-registration/EmailAddress"
import InlineParts from "@/components/credit-registration/InlineParts"
import {
  getAccountLinkingStatsQueryKey,
  listAccountLinkingEmailsQueryKey,
  listCreditRegistrationsForAdminQueryKey,
} from "@/generated/api/@tanstack/react-query.generated"
import { adminResendAccountLinkingEmail } from "@/generated/api/sdk.generated"
import type { AdminResendAccountLinkingEmailResult } from "@/generated/api/types.generated"
import type { DialogAction } from "@/shared-module/components"
import { Checkbox, Dialog } from "@/shared-module/components"

import { BUTTON_PRIMARY, CREDIT_REGISTRATION_NS } from "../constants"
import { RESEND_QUEUED } from "../resendOutcome"
import { dialogFormCss, noteCss, proseCss } from "../styles"
import { useActionResult } from "../useActionResult"
import type { DialogOpenState } from "./AdminActionDialog"
import { sendStatusLabel } from "./adminCreditRegistrationCopy"
import { AUDIT_ACTION } from "./auditActions"
import { ResendOutcomeNotice } from "./linkingCandidate"
import LinkingEmailHistoryTable from "./LinkingEmailHistoryTable"
import { LINKING_EMAIL_HISTORY_KEY } from "./lookIntoHooks"
import { ReasonField, useReasonRequiredForm } from "./ReasonConfirmDialog"

interface Props extends DialogOpenState {
  studentNumber: string
  /** The course or mooc.fi target the mail is for. */
  courseOrTargetId: string
  courseName: string
  /** Called with each send's result, for a caller that lists this person's emails. */
  onSent?: (result: AdminResendAccountLinkingEmailResult) => void
}

interface Fields {
  override_rate_caps: boolean
  reason: string
}

const DEFAULT_FIELDS: Fields = { override_rate_caps: false, reason: "" }

/**
 * Sends the account-linking mail for one person and course again.
 *
 * The override retires the mails the caps count rather than relaxing a cap, so it needs a reason;
 * an ordinary resend does not. Controlled, so a row's overflow menu can open it.
 */
const AdminResendLinkingEmailDialog: React.FC<Props> = ({
  isOpen,
  onClose,
  studentNumber,
  courseOrTargetId,
  courseName,
  onSent,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const queryClient = useQueryClient()
  const { control, handleSubmit, watch, reset } = useReasonRequiredForm<Fields>(DEFAULT_FIELDS)
  const override = watch("override_rate_caps")

  const { result, setResult, mutation } = useActionResult(
    (fields: Fields) =>
      adminResendAccountLinkingEmail({
        body: {
          student_number: studentNumber,
          course_or_target_id: courseOrTargetId,
          override_rate_caps: fields.override_rate_caps,
          reason: fields.reason.trim() === "" ? null : fields.reason.trim(),
        },
      }),
    (sent) => {
      if (sent.outcome === RESEND_QUEUED) {
        reset(DEFAULT_FIELDS)
      }
      void queryClient.invalidateQueries({ queryKey: [LINKING_EMAIL_HISTORY_KEY] })
      onSent?.(sent)
    },
  )
  // Pressing again would only run into, or override, the mail just claimed.
  const isJustQueued = result?.outcome === RESEND_QUEUED

  const closeDialog = () => {
    onClose()
    if (result) {
      setResult(null)
      // Deferred to close, not fired from onSuccess: a resend that lifts this row out of the
      // stale-addresses table it's rendered in would otherwise unmount the dialog — and the
      // outcome it's showing — the moment the refetch lands.
      void Promise.all([
        queryClient.invalidateQueries({ queryKey: getAccountLinkingStatsQueryKey() }),
        queryClient.invalidateQueries({ queryKey: listCreditRegistrationsForAdminQueryKey() }),
        queryClient.invalidateQueries({ queryKey: listAccountLinkingEmailsQueryKey() }),
      ])
    }
  }

  const submit = handleSubmit((fields) => mutation.mutate(fields))
  const actions: readonly [DialogAction] = [
    {
      label: t("button-text-resend-linking-email"),
      variant: BUTTON_PRIMARY,
      isLoading: mutation.isPending,
      disabled: isJustQueued,
      onPress: () => void submit(),
    },
  ]

  return (
    <Dialog
      open={isOpen}
      onClose={closeDialog}
      title={t("button-text-resend-linking-email")}
      actions={actions}
    >
      <div className={dialogFormCss}>
        {result && (
          <ResendOutcomeNotice result={result}>
            {result.linking_emails.map((mail) => (
              <InlineParts
                key={mail.id}
                parts={[
                  <EmailAddress key="to" address={mail.emailed_to} />,
                  sendStatusLabel(t, mail.send_status.email_send_status),
                ]}
              />
            ))}
          </ResendOutcomeNotice>
        )}
        <form className={dialogFormCss} onSubmit={submit}>
          <p className={proseCss}>
            {t("credit-registration-admin-resend-dialog-target", {
              studentNumber,
              course: courseName,
            })}
          </p>
          <p className={noteCss}>{t("credit-registration-admin-resend-registry-addresses-only")}</p>
          <Checkbox
            name="override_rate_caps"
            control={control}
            label={t("credit-registration-admin-resend-override-label")}
            description={t("credit-registration-admin-resend-override-description")}
          />
          <ReasonField
            control={control}
            auditAction={AUDIT_ACTION.RESEND_LINK_EMAIL}
            description={t("credit-registration-admin-resend-reason-description")}
            isRequired={override}
          />
        </form>
        <LinkingEmailHistoryTable of={{ studentNumber }} />
      </div>
    </Dialog>
  )
}

export default AdminResendLinkingEmailDialog
