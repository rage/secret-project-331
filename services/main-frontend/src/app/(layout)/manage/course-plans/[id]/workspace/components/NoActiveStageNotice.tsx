"use client"

import { useTranslation } from "react-i18next"

import type {
  CourseDesignerCourseStatus,
  CourseDesignerPlan,
  CourseDesignerPlanStageWithTasks,
} from "@/generated/api/types.generated"
import {
  manageCoursePlanScheduleRoute,
  manageCourseRoute,
} from "@/shared-module/common/utils/routes"
import { Button, Link } from "@/shared-module/components"

import { formatPlanDate } from "../../../coursePlanDates"
import { stageLabel } from "../../../coursePlanStages"
import { usePlanArchiveActions } from "../../../hooks/usePlanArchiveActions"
import StageContextNotice from "./StageContextNotice"

interface NoActiveStageNoticeProps {
  plan: CourseDesignerPlan
  stages: CourseDesignerPlanStageWithTasks[]
  courseStatus: CourseDesignerCourseStatus | null
}

/**
 * Explains why a plan without an active stage has none: every stage is done, or the schedule is
 * not confirmed yet. Renders nothing for other plan states.
 */
export default function NoActiveStageNotice({
  plan,
  stages,
  courseStatus,
}: NoActiveStageNoticeProps) {
  const { t, i18n } = useTranslation()
  const { archive, isPending: isArchivePending } = usePlanArchiveActions(plan.id)

  if (plan.status === "Draft" || plan.status === "Scheduling") {
    return (
      <StageContextNotice
        eyebrow={t("course-plans-schedule-unconfirmed-eyebrow")}
        title={t("course-plans-schedule-unconfirmed-title")}
        body={t("course-plans-schedule-unconfirmed-body")}
        actions={
          <Link
            href={manageCoursePlanScheduleRoute(plan.id)}
            styledAsButton
            variant="tertiary"
            size="small"
          >
            {t("course-plans-schedule-unconfirmed-go-to-schedule")}
          </Link>
        }
      />
    )
  }

  if (plan.status !== "Completed") {
    return null
  }

  const lastStage = stages.find((stage) => stage.stage === "Evaluation")
  const completedAt = lastStage?.actual_completed_at
  const body = [
    lastStage && completedAt
      ? t("course-plans-plan-finished-completed-on", {
          stage: stageLabel(lastStage.stage, t),
          date: formatPlanDate(completedAt, i18n.language),
        })
      : null,
    t("course-plans-plan-finished-still-editable"),
  ]
    .filter((sentence) => sentence !== null)
    .join(" ")

  return (
    <StageContextNotice
      eyebrow={t("course-plans-plan-finished-eyebrow")}
      title={t("course-plans-plan-finished-title")}
      body={body}
      actions={
        <>
          {courseStatus && (
            <Link
              href={manageCourseRoute(courseStatus.course_id)}
              styledAsButton
              variant="tertiary"
              size="small"
            >
              {t("course-plans-course-status-manage-course", { name: courseStatus.name })}
            </Link>
          )}
          <Button
            variant="tertiary"
            size="small"
            onClick={() => void archive()}
            disabled={isArchivePending}
          >
            {t("course-plans-archive-plan")}
          </Button>
        </>
      }
    />
  )
}
