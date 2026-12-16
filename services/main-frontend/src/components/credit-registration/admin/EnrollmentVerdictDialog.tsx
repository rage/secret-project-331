"use client"

import React from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { adminTransitionCreditRegistration } from "@/generated/api/sdk.generated"
import type { AdminTransitionCreditRegistrationResult } from "@/generated/api/types.generated"
import type { DialogAction } from "@/shared-module/components"
import { Dialog, ErrorNotice } from "@/shared-module/components"

import {
  APPLIED,
  BUTTON_PRIMARY,
  CREDIT_REGISTRATION_NS,
  DENSITY_COMPACT,
  REASON_BESIDE,
} from "../constants"
import { refusalSentence } from "../resubmissionRefusal"
import { dialogFormCss, proseCss } from "../styles"
import { useActionResult } from "../useActionResult"
import type { DialogOpenState } from "./AdminActionDialog"
import { useInvalidateAttentionItems } from "./adminCreditRegistrationHooks"
import type { ActionResult } from "./AdminTransitionBlock"
import type { EnrollmentVerdictKind, VerdictMessageValues } from "./enrollmentVerdicts"
import { VERDICT_KIND, verdictAction } from "./enrollmentVerdicts"
import { VerdictMessageFields, WrongCourseField } from "./VerdictMessageFields"

/**
 * Records that an admin checked Sisu by hand and found the student not enrolled, or enrolled on
 * the wrong course, for an admin who already knows the answer. The "Look into this" dialog reaches
 * the same verdicts by its steps.
 */
const EnrollmentVerdictDialog: React.FC<
  DialogOpenState & {
    kind: EnrollmentVerdictKind
    registrationId: string
    courseCode: string | null | undefined
    onResult: (result: ActionResult) => void
  }
> = ({ isOpen, onClose, kind, registrationId, courseCode, onResult }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const invalidate = useInvalidateAttentionItems({ registrationId })
  const { control, handleSubmit, watch, reset } = useForm<VerdictMessageValues>({
    defaultValues: { emailStudent: true, message: "", wrongCourse: "" },
  })
  const isWrongCourse = kind === VERDICT_KIND.wrongCourse
  const title = isWrongCourse
    ? t("credit-registration-look-into-mark-wrong-course")
    : t("credit-registration-look-into-mark-not-enrolled")

  const { mutation } = useActionResult(
    (fields: VerdictMessageValues) =>
      adminTransitionCreditRegistration({
        path: { credit_registration_id: registrationId },
        body: { action: verdictAction(kind, fields) },
      }),
    (result: AdminTransitionCreditRegistrationResult) => {
      onResult({
        isApplied: result.outcome === APPLIED,
        message:
          result.outcome === APPLIED
            ? isWrongCourse
              ? t("credit-registration-look-into-done-wrong-course")
              : t("credit-registration-look-into-done-not-enrolled")
            : refusalSentence(t, result.refusal),
      })
      close()
      void invalidate()
    },
  )

  const close = () => {
    onClose()
    reset()
  }
  const isWrongCourseMissing = isWrongCourse && watch("wrongCourse").trim() === ""
  const submit = handleSubmit((fields) => mutation.mutate(fields))
  const actions: readonly [DialogAction] = [
    {
      label: title,
      variant: BUTTON_PRIMARY,
      isLoading: mutation.isPending,
      disabledReason: isWrongCourseMissing
        ? t("credit-registration-look-into-blocker-write-wrong-course")
        : undefined,
      disabledReasonDisplay: REASON_BESIDE,
      onPress: () => void submit(),
    },
  ]

  return (
    <Dialog open={isOpen} onClose={close} title={title} actions={actions}>
      <form className={dialogFormCss} onSubmit={submit}>
        {mutation.isError && <ErrorNotice error={mutation.error} density={DENSITY_COMPACT} />}
        <p className={proseCss}>
          {isWrongCourse
            ? t("credit-registration-look-into-mark-wrong-course-description", {
                code: courseCode ?? "",
              })
            : t("credit-registration-look-into-mark-not-enrolled-description")}
        </p>
        {isWrongCourse && <WrongCourseField control={control} />}
        <VerdictMessageFields control={control} />
      </form>
    </Dialog>
  )
}

export default EnrollmentVerdictDialog
