"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { TIME_DATE, TONE } from "@/components/credit-registration/constants"
import CreditRegistrationStatusCell from "@/components/credit-registration/CreditRegistrationStatusCell"
import { emptyStateCss, rowCss } from "@/components/credit-registration/styles"
import type {
  CourseCreditRegistration,
  CourseEnrollmentInfo,
  CourseModuleCompletion,
} from "@/generated/api/types.generated"
import { Badge, RelativeTime, Table, type TableColumnDef } from "@/shared-module/components"

import { computeModuleTimings, type ModuleTiming } from "../lib/durations"
import Duration from "./Duration"

const COLUMN_ID = {
  MODULE: "module",
  COMPLETED: "completed",
  SINCE_ENROLLED: "sinceEnrolled",
  RESULT: "result",
  REGISTRATION: "registration",
} as const

export interface ModuleCompletionsTableProps {
  enrollment: CourseEnrollmentInfo
  /**
   * This course's credit registrations keyed by module. Null leaves the Credits column out
   * entirely — either the viewer may not read registrations, or the course has none.
   */
  registrationByModuleId: Map<string, CourseCreditRegistration> | null
}

/** Gaps shorter than this are implausible for genuine work. */
const SUSPICIOUSLY_FAST_GAP_SECONDS = 300

const stackedDurationCss = css`
  display: grid;
  gap: 2px;
`

const secondaryDurationCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  color: var(--color-gray-500);
  font-size: var(--font-size-1);
`

const suspiciouslyFastCss = css`
  color: var(--color-crimson-700);
`

/**
 * Per-module completion breakdown: time since enrolment, time since the previous module, and
 * where its credits got to in Sisu. Both durations come from `completion_date`; neither is stored.
 */
const ModuleCompletionsTable: React.FC<ModuleCompletionsTableProps> = ({
  enrollment,
  registrationByModuleId,
}) => {
  const { t } = useTranslation()

  const enrolledAt = new Date(enrollment.first_enrolled_at)
  const timings = computeModuleTimings(
    enrollment.course_module_completions,
    (c) => new Date(c.completion_date),
    enrolledAt,
  )

  if (timings.length === 0) {
    return <p className={emptyStateCss}>{t("no-module-completions-yet")}</p>
  }

  const moduleName = (courseModuleId: string): string => {
    const courseModule = enrollment.course_modules.find((m) => m.id === courseModuleId)
    return courseModule?.name ?? t("default-module")
  }

  const columns: TableColumnDef<ModuleTiming<CourseModuleCompletion>>[] = [
    {
      id: COLUMN_ID.MODULE,
      header: t("label-module"),
      cell: ({ row }) => moduleName(row.original.completion.course_module_id),
      meta: { grow: true },
    },
    {
      id: COLUMN_ID.COMPLETED,
      header: t("label-completed"),
      cell: ({ row }) => (
        <RelativeTime at={row.original.completedAt.toISOString()} absoluteTime={TIME_DATE} />
      ),
      meta: { nowrap: true },
    },
    {
      id: COLUMN_ID.SINCE_ENROLLED,
      header: t("label-since-enrolled"),
      cell: ({ row }) => (
        <span className={stackedDurationCss}>
          <Duration seconds={row.original.sinceEnrollmentSeconds} />
          {row.original.gapSeconds !== null && (
            <span className={secondaryDurationCss}>
              {t("label-gap-since-previous")}
              <Duration seconds={row.original.gapSeconds} />
              {row.original.gapSeconds < SUSPICIOUSLY_FAST_GAP_SECONDS && (
                <span className={suspiciouslyFastCss}>
                  {t("badge-completed-under-minutes", {
                    minutes: SUSPICIOUSLY_FAST_GAP_SECONDS / 60,
                  })}
                </span>
              )}
            </span>
          )}
        </span>
      ),
      meta: { nowrap: true },
    },
    {
      id: COLUMN_ID.RESULT,
      header: t("label-result"),
      cell: ({ row }) => (
        <span className={rowCss}>
          {row.original.completion.passed ? (
            <Badge tone={TONE.SUCCESS}>
              {row.original.completion.grade !== null && row.original.completion.grade !== undefined
                ? t("passed-with-grade", { grade: row.original.completion.grade })
                : t("label-passed")}
            </Badge>
          ) : (
            <Badge tone={TONE.NEUTRAL}>{t("label-not-passed")}</Badge>
          )}
          {row.original.completion.needs_to_be_reviewed ? (
            <Badge tone={TONE.WARNING} title={t("hidden-from-student-explanation")}>
              {t("badge-hidden-from-student")}
            </Badge>
          ) : null}
          {row.original.completion.completion_granter_user_id ? (
            <Badge tone={TONE.INFO}>{t("badge-manual-completion")}</Badge>
          ) : null}
        </span>
      ),
    },
  ]

  if (registrationByModuleId) {
    columns.push({
      id: COLUMN_ID.REGISTRATION,
      header: t("credit-registration-column-registration"),
      cell: ({ row }) => {
        const registration = registrationByModuleId.get(row.original.completion.course_module_id)
        return registration ? (
          <CreditRegistrationStatusCell registration={registration} />
        ) : (
          <AbsentValue />
        )
      },
      meta: { grow: true },
    })
  }

  return (
    <Table
      caption={t("heading-module-completions")}
      rowKey={(row) => row.completion.id}
      rows={timings}
      columns={columns}
    />
  )
}

export default ModuleCompletionsTable
