"use client"

import { useRouter } from "next/navigation"
import React from "react"
import { useTranslation } from "react-i18next"

import {
  adminPauseCourseModuleCreditRegistration,
  adminResumeCourseModuleCreditRegistration,
  adminSetCourseModulePartialAttainment,
} from "@/generated/api/sdk.generated"
import { manageCourseModulesRoute } from "@/shared-module/common/utils/routes"
import { Menu } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS } from "../constants"
import { useInvalidateCourseStats } from "./adminCreditRegistrationHooks"
import { AUDIT_ACTION } from "./auditActions"
import { usePauseResumeAction } from "./usePauseResumeAction"
import { useReasonConfirmAction } from "./useReasonConfirmAction"

interface Props {
  courseId: string
  courseModuleId: string
  courseModuleName: string
  paused: boolean
  completesAsPartialAttainment: boolean
}

/**
 * Pause/resume, whether registrations end as a partial attainment, and the configuration link for
 * one course module's row, collapsed behind one menu.
 */
const AdminCourseModulePauseButton: React.FC<Props> = ({
  courseId,
  courseModuleId,
  courseModuleName,
  paused,
  completesAsPartialAttainment,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const router = useRouter()
  const invalidateCourseStats = useInvalidateCourseStats()

  const { pauseItem, resumeItem, dialog } = usePauseResumeAction({
    pauseAuditAction: AUDIT_ACTION.PAUSE_COURSE_MODULE,
    pause: (fields) =>
      adminPauseCourseModuleCreditRegistration({
        path: { course_module_id: courseModuleId },
        body: { reason: fields.reason },
      }),
    resume: () =>
      adminResumeCourseModuleCreditRegistration({
        path: { course_module_id: courseModuleId },
        body: { reason: null },
      }),
    invalidate: () => void invalidateCourseStats(),
    resumeConfirmMessage: t("credit-registration-admin-course-resume-confirm", {
      module: courseModuleName,
    }),
    pauseActionLabel: t("button-text-credit-registration-course-pause"),
    resumeActionLabel: t("button-text-credit-registration-course-resume"),
    pauseDialogTitle: t("credit-registration-admin-course-pause-title", {
      module: courseModuleName,
    }),
    pauseReasonDescription: t("credit-registration-admin-course-pause-reason-description"),
  })

  const partialAttainment = useReasonConfirmAction({
    mutationFn: (fields) =>
      adminSetCourseModulePartialAttainment({
        path: { course_module_id: courseModuleId },
        body: {
          completes_as_partial_attainment: !completesAsPartialAttainment,
          reason: fields.reason,
        },
      }),
    auditAction: AUDIT_ACTION.SET_COURSE_MODULE_PARTIAL_ATTAINMENT,
    invalidate: () => void invalidateCourseStats(),
    buttonLabel: completesAsPartialAttainment
      ? t("button-text-credit-registration-stop-expecting-partial-attainment")
      : t("button-text-credit-registration-expect-partial-attainment"),
    dialogTitle: t("credit-registration-admin-partial-attainment-title", {
      module: courseModuleName,
    }),
    dialogMessage: completesAsPartialAttainment
      ? t("credit-registration-admin-partial-attainment-off-description")
      : t("credit-registration-admin-partial-attainment-on-description"),
  })

  return (
    <>
      <Menu
        aria-label={t("credit-registration-admin-course-row-actions", {
          module: courseModuleName,
        })}
        items={[
          paused ? resumeItem : pauseItem,
          partialAttainment.item,
          {
            // oxlint-disable-next-line i18next/no-literal-string -- menu item identity, not user-facing text
            key: "edit",
            label: t("credit-registration-admin-edit-module-configuration"),
            onAction: () => router.push(manageCourseModulesRoute(courseId)),
          },
        ]}
      />
      {dialog}
      {partialAttainment.dialog}
    </>
  )
}

export default AdminCourseModulePauseButton
