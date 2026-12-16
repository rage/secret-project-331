"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { adminUnlinkStudentNumber } from "@/generated/api/sdk.generated"
import { Menu } from "@/shared-module/components"

import { BUTTON_SECONDARY, BUTTON_SMALL, CREDIT_REGISTRATION_NS } from "../constants"
import { useInvalidateAfterLinkingChange } from "./adminCreditRegistrationHooks"
import { AUDIT_ACTION } from "./auditActions"
import { useReasonConfirmAction } from "./useReasonConfirmAction"

export const UNLINK_PRESENTATION = { menu: "menu", button: "button" } as const

/**
 * Unlinking an account's student number, behind a dialog that asks for a reason. A table row keeps
 * it in its actions menu; a page about one person shows it as a button beside the number.
 */
const UnlinkStudentNumberAction: React.FC<{
  verifiedStudentNumberId: string
  number: string
  presentation: (typeof UNLINK_PRESENTATION)[keyof typeof UNLINK_PRESENTATION]
}> = ({ verifiedStudentNumberId, number, presentation }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const invalidateAfterLinkingChange = useInvalidateAfterLinkingChange()
  const { button, item, dialog } = useReasonConfirmAction({
    auditAction: AUDIT_ACTION.UNLINK_STUDENT_NUMBER,
    mutationFn: (fields) =>
      adminUnlinkStudentNumber({
        path: { verified_student_number_id: verifiedStudentNumberId },
        body: { reason: fields.reason },
      }),
    // Unlinking recomputes preconditions synchronously, so registration state moves too.
    invalidate: () => void invalidateAfterLinkingChange(),
    buttonLabel: t("button-text-unlink"),
    dialogTitle: t("button-text-unlink"),
    dialogMessage: t("credit-registration-admin-unlink-warning", { number }),
    isDestructive: true,
    buttonVariant: BUTTON_SECONDARY,
    buttonSize: BUTTON_SMALL,
  })

  return (
    <>
      {presentation === UNLINK_PRESENTATION.button ? (
        button
      ) : (
        <Menu
          aria-label={t("credit-registration-admin-row-actions", { student: number })}
          items={[item]}
        />
      )}
      {dialog}
    </>
  )
}

export default UnlinkStudentNumberAction
