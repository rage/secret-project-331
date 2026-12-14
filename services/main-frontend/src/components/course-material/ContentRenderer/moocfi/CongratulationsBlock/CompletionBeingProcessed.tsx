"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { useOwnCourseProgress } from "@/hooks/course-material/useOwnCourseProgress"
import { baseTheme } from "@/shared-module/common/styles"
import { meetsCompletionRequirements } from "@/utils/completionThresholds"

interface CompletionBeingProcessedProps {
  courseInstanceId: string
  courseModuleId: string
}

/**
 * Stands in for the congratulations while a module that completes by its requirements alone has
 * them met but no completion yet, as the profile's studies page says too.
 */
const CompletionBeingProcessed: React.FC<CompletionBeingProcessedProps> = ({
  courseInstanceId,
  courseModuleId,
}) => {
  const { t } = useTranslation()
  const progress = useOwnCourseProgress(courseInstanceId)
  const moduleProgress = progress.data?.find((module) => module.course_module_id === courseModuleId)
  if (
    moduleProgress?.completion_method !== "by_requirements" ||
    !meetsCompletionRequirements(moduleProgress)
  ) {
    return null
  }
  return (
    <p
      className={css`
        color: ${baseTheme.colors.gray[600]};
        text-align: center;
      `}
    >
      {t("label-completion-being-processed")}
    </p>
  )
}

export default CompletionBeingProcessed
