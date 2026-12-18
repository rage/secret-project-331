"use client"

import { css } from "@emotion/css"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import {
  BADGE_COMPACT,
  CREDIT_REGISTRATION_NS,
  TIME_DATE,
  TONE,
} from "@/components/credit-registration/constants"
import CreditRegistrationStatusCell from "@/components/credit-registration/CreditRegistrationStatusCell"
import { StackedCell } from "@/components/credit-registration/StackedCell"
import { emptyStateCss, noteCss } from "@/components/credit-registration/styles"
import type {
  CourseCreditRegistration,
  CourseEnrollmentInfo,
  CourseModuleCompletion,
  CourseModuleInfo,
} from "@/generated/api/types.generated"
import ietfLanguageTagToHumanReadableName from "@/shared-module/common/utils/ietfLanguageTagToHumanReadableName"
import { formatNumber } from "@/shared-module/common/utils/numbers"
import {
  Badge,
  DescriptionList,
  RelativeTime,
  Table,
  type TableColumnDef,
} from "@/shared-module/components"
import { formatDuration } from "@/utils/moduleTimeline"

import { finalGrade, missingRegistrationReason } from "../lib/completions"
import { registrationStatusDate } from "../lib/creditRegistrations"
import { computeModuleTimings, type ModuleTiming } from "../lib/durations"
import { NARROW, narrowFieldListCss } from "./narrowLayout"

const COLUMN_ID = {
  COURSE_CODE: "courseCode",
  MODULE: "module",
  CREDITS: "credits",
  FINAL_GRADE: "finalGrade",
  LANGUAGE: "language",
  COMPLETED: "completed",
  REGISTRATION: "registration",
  PACING: "pacing",
} as const

const ALIGN_END = "end" as const
const LAYOUT_ROW = "row" as const
const SIZE_COMPACT = "compact" as const

export interface ModuleCompletionsTableProps {
  enrollment: CourseEnrollmentInfo
  /**
   * This course's credit registrations keyed by module. Null leaves the registration column out
   * entirely: the viewer may not read registrations, or they have not loaded.
   */
  registrationByModuleId: Map<string, CourseCreditRegistration> | null
}

/** Gaps shorter than this are implausible for genuine work. */
const SUSPICIOUSLY_FAST_GAP_SECONDS = 300

type Row = ModuleTiming<CourseModuleCompletion>

const stackCss = css`
  display: grid;
  gap: var(--space-1);
  justify-items: start;
`

const strongCss = css`
  font-weight: 600;
`

const suspiciouslyFastCss = css`
  color: var(--color-crimson-700);
`

const sectionCss = css`
  display: grid;
  gap: var(--space-2);
  min-width: 0;
`

const wideOnlyCss = css`
  ${NARROW} {
    display: none;
  }
`

const recordListCss = css`
  display: none;
  margin: 0;
  padding: 0;
  list-style: none;
  border-top: 1px solid var(--color-clear-300);

  ${NARROW} {
    display: block;
  }
`

const recordCss = css`
  display: grid;
  gap: var(--space-3);
  padding: var(--space-3-5) 0;
  border-bottom: 1px solid var(--color-clear-300);
`

const recordTitleCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: 0 var(--space-3);
  margin: 0;
  font-size: var(--font-size-1);
`

const FinalGradeValue: React.FC<{ completion: CourseModuleCompletion }> = ({ completion }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const result = finalGrade(completion)
  return (
    <span className={strongCss}>
      {result.kind === "grade"
        ? result.grade
        : result.kind === "pass"
          ? t("grade-pass")
          : t("label-not-passed")}
    </span>
  )
}

/**
 * One course's module completions: a table on a wide screen and a record per module on a narrow
 * one, both with the same fields in the same order. Pacing is derived from `completion_date`, as no
 * duration is stored.
 */
const ModuleCompletionsTable: React.FC<ModuleCompletionsTableProps> = ({
  enrollment,
  registrationByModuleId,
}) => {
  const { t, i18n } = useTranslation()
  const labelId = useId()

  const timings = computeModuleTimings(
    enrollment.course_module_completions,
    (c) => new Date(c.completion_date),
    new Date(enrollment.first_enrolled_at),
  )

  if (timings.length === 0) {
    return <p className={emptyStateCss}>{t("no-module-completions-yet")}</p>
  }

  const moduleOf = (row: Row): CourseModuleInfo | undefined =>
    enrollment.course_modules.find((m) => m.id === row.completion.course_module_id)

  // The default module has no name of its own; students see it under the course's name.
  const moduleName = (row: Row): string | null => {
    const courseModule = moduleOf(row)
    return courseModule ? (courseModule.name ?? enrollment.course.name) : null
  }

  const courseCode = (row: Row): string | null => moduleOf(row)?.uh_course_code?.trim() || null

  const credits = (row: Row): React.ReactNode => {
    const ects = moduleOf(row)?.ects_credits
    return ects === null || ects === undefined ? (
      <AbsentValue />
    ) : (
      t("credits-abbreviated", { credits: formatNumber(ects, i18n.language) })
    )
  }

  const grade = (row: Row): React.ReactNode => <FinalGradeValue completion={row.completion} />

  const language = (row: Row): string =>
    ietfLanguageTagToHumanReadableName(row.completion.completion_language, i18n.language)

  const completedAt = (row: Row): React.ReactNode => (
    <RelativeTime at={row.completedAt.toISOString()} absoluteTime={TIME_DATE} />
  )

  const completedNote = (row: Row): string | null =>
    row.completion.completion_granter_user_id ? t("added-by-a-teacher") : null

  // The review hold is not registration data, so it stays visible without the registration column.
  const completed = (row: Row): React.ReactNode =>
    !registrationByModuleId && row.completion.needs_to_be_reviewed ? (
      <span className={stackCss}>
        <StackedCell line={completedAt(row)} note={completedNote(row)} />
        <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
          {t("awaiting-review")}
        </Badge>
        <span className={noteCss}>{t("badge-hidden-from-student")}</span>
      </span>
    ) : (
      <StackedCell line={completedAt(row)} note={completedNote(row)} />
    )

  const pacing = (row: Row): string =>
    t("pacing-after-enrolling", { duration: formatDuration(row.sinceEnrollmentSeconds, t) })

  const pacingNote = (row: Row): React.ReactNode => {
    const gapSeconds = row.gapSeconds
    if (gapSeconds === null) {
      return null
    }
    return (
      <>
        {t("pacing-after-previous-module", { duration: formatDuration(gapSeconds, t) })}
        {gapSeconds < SUSPICIOUSLY_FAST_GAP_SECONDS && (
          <>
            {" "}
            <span className={suspiciouslyFastCss}>
              {t("badge-completed-under-minutes", {
                minutes: SUSPICIOUSLY_FAST_GAP_SECONDS / 60,
              })}
            </span>
          </>
        )}
      </>
    )
  }

  const registration = (row: Row): React.ReactNode => {
    const live = registrationByModuleId?.get(row.completion.course_module_id)
    const isHeld = row.completion.needs_to_be_reviewed
    if (live) {
      return (
        <span className={stackCss}>
          <CreditRegistrationStatusCell registration={live} />
          <span className={noteCss}>
            <RelativeTime at={registrationStatusDate(live)} absoluteTime={TIME_DATE} />
          </span>
          {isHeld && (
            <>
              <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
                {t("awaiting-review")}
              </Badge>
              <span className={noteCss}>{t("badge-hidden-from-student")}</span>
            </>
          )}
        </span>
      )
    }
    const reason = missingRegistrationReason(row.completion)
    // Completions registered through the earlier flow have no row either, so without a reason
    // nothing can be said about where the credits are.
    if (reason === null) {
      return <AbsentValue />
    }
    return (
      <span className={stackCss}>
        {reason === "awaiting_review" && (
          <Badge tone={TONE.WARNING} size={BADGE_COMPACT}>
            {t("awaiting-review")}
          </Badge>
        )}
        {reason === "not_eligible" && (
          <Badge tone={TONE.NEUTRAL} size={BADGE_COMPACT}>
            {t("not-eligible-for-credits")}
          </Badge>
        )}
        <span className={noteCss}>{t("not-sent-to-sisu")}</span>
        {reason === "awaiting_review" && (
          <span className={noteCss}>{t("badge-hidden-from-student")}</span>
        )}
      </span>
    )
  }

  const columns: TableColumnDef<Row>[] = [
    {
      id: COLUMN_ID.COURSE_CODE,
      header: t("label-course-code"),
      cell: ({ row }) => {
        const code = courseCode(row.original)
        return code ? <span className={strongCss}>{code}</span> : <AbsentValue />
      },
      meta: { nowrap: true },
    },
    {
      id: COLUMN_ID.MODULE,
      header: t("label-module"),
      cell: ({ row }) => moduleName(row.original) ?? <AbsentValue />,
      meta: { grow: true, isRowHeader: true },
    },
    {
      id: COLUMN_ID.CREDITS,
      header: t("label-credits"),
      cell: ({ row }) => credits(row.original),
      meta: { nowrap: true, align: ALIGN_END },
    },
    {
      id: COLUMN_ID.FINAL_GRADE,
      header: t("label-final-grade"),
      cell: ({ row }) => grade(row.original),
      meta: { nowrap: true },
    },
    {
      id: COLUMN_ID.LANGUAGE,
      header: t("label-language"),
      cell: ({ row }) => language(row.original),
    },
    {
      id: COLUMN_ID.COMPLETED,
      header: t("label-completed"),
      cell: ({ row }) => completed(row.original),
      meta: { nowrap: true },
    },
  ]
  if (registrationByModuleId) {
    columns.push({
      id: COLUMN_ID.REGISTRATION,
      header: t("label-registration-in-sisu"),
      cell: ({ row }) => registration(row.original),
    })
  }
  columns.push({
    id: COLUMN_ID.PACING,
    header: t("label-pacing"),
    cell: ({ row }) => <StackedCell line={pacing(row.original)} note={pacingNote(row.original)} />,
    meta: { nowrap: true },
  })

  return (
    <div className={sectionCss}>
      <p id={labelId} className={noteCss}>
        {t("heading-module-completions")}
      </p>
      <div className={wideOnlyCss}>
        <Table
          labelledBy={labelId}
          rowKey={(row) => row.completion.id}
          rows={timings}
          columns={columns}
        />
      </div>
      <ul className={recordListCss} aria-labelledby={labelId}>
        {timings.map((row) => (
          <li key={row.completion.id} className={recordCss}>
            <p className={recordTitleCss}>
              {courseCode(row) && <span className={strongCss}>{courseCode(row)}</span>}
              <span>{moduleName(row)}</span>
            </p>
            <DescriptionList
              layout={LAYOUT_ROW}
              size={SIZE_COMPACT}
              className={narrowFieldListCss}
              items={[
                { label: t("label-credits"), value: credits(row) },
                { label: t("label-final-grade"), value: grade(row) },
                { label: t("label-language"), value: language(row) },
                {
                  label: t("label-completed"),
                  value: completed(row),
                },
                ...(registrationByModuleId
                  ? [{ label: t("label-registration-in-sisu"), value: registration(row) }]
                  : []),
                { label: t("label-pacing"), value: pacing(row), secondary: pacingNote(row) },
              ]}
            />
          </li>
        ))}
      </ul>
    </div>
  )
}

export default ModuleCompletionsTable
