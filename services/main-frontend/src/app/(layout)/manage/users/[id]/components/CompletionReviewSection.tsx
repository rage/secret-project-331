"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { getUserSuspectedCheatersOptions } from "@/generated/api/@tanstack/react-query.generated"
import type {
  CourseEnrollmentInfo,
  SuspectedCheaterStatus,
  UserSuspectedCheaterInfo,
} from "@/generated/api/types.generated"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"
import useUserInfo from "@/shared-module/common/hooks/useUserInfo"
import { baseTheme } from "@/shared-module/common/styles"
import { manageCourseOtherCheatersSuspectedRoute } from "@/shared-module/common/utils/routes"
import { dateToString } from "@/shared-module/common/utils/time"
import {
  Badge,
  Meter,
  QueryResult,
  SENTENCE_SEPARATOR,
  Link,
  sectionHeadingCss,
} from "@/shared-module/components"

import { ratioPercent, toHours } from "../lib/durations"

export interface CompletionReviewSectionProps {
  userId: string
  enrollments: CourseEnrollmentInfo[]
}

// The two minimum column widths add up to more than a phone is wide, so below that they stack.
const rowCss = css`
  display: grid;
  grid-template-columns: minmax(12rem, 1fr) minmax(14rem, 20rem);
  gap: 0.35rem 1.5rem;
  align-items: center;
  padding: 0.85rem 0;
  border-bottom: 1px solid ${baseTheme.colors.clear[300]};

  @media (max-width: 30rem) {
    grid-template-columns: minmax(0, 1fr);
  }
`

const courseCss = css`
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
`

const courseHeadCss = css`
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 0.5rem;
`

const courseLinkCss = css`
  font-weight: 600;
  color: ${baseTheme.colors.blue[600]};
  text-decoration: none;

  &:hover {
    text-decoration: underline;
  }
`

const meterWrapCss = css`
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
`

const meterValueCss = css`
  align-self: flex-end;
  color: ${baseTheme.colors.gray[700]};
  font-weight: 600;
  font-size: 0.85rem;
  font-variant-numeric: tabular-nums;
`

const explanationCss = css`
  color: ${baseTheme.colors.gray[500]};
  font-size: 0.85rem;
  margin: 0 0 0.75rem;
`

const metaCss = css`
  color: ${baseTheme.colors.gray[500]};
  font-size: 0.85rem;
  font-variant-numeric: tabular-nums;
`

// Tone shared by the status Badge and the duration Meter (values valid for both tone unions).
const STATUS_TONE: Record<SuspectedCheaterStatus, "neutral" | "warning" | "danger"> = {
  Flagged: "warning",
  ConfirmedCheating: "danger",
  Dismissed: "neutral",
}

/**
 * Whether the server leaves this user's review state out for the viewer: `undefined` until known.
 *
 * Follows from who is looking and never from whether there is a case, so the notice shown for it
 * reveals nothing.
 */
const useIsReviewStateHidden = (userId: string): boolean | undefined => {
  const mayReview = useAuthorizeMultiple([
    { action: { type: "review_integrity" }, resource: { type: "global_permissions" } },
  ]).data?.[0]
  const viewerId = useUserInfo().data?.user_id
  if (mayReview === undefined || viewerId === undefined) {
    return undefined
  }
  return !mayReview || viewerId === userId
}

const useStatusLabel = () => {
  const { t } = useTranslation()
  return (status: SuspectedCheaterStatus): string => {
    switch (status) {
      case "Flagged":
        return t("status-flagged")
      case "ConfirmedCheating":
        return t("status-confirmed-cheating")
      case "Dismissed":
        return t("status-dismissed")
    }
  }
}

/**
 * Read-only cross-course view of the student's suspected-cheating records: per course a status badge
 * and a duration-vs-threshold meter. Teachers confirm/dismiss on the per-course cheaters page, linked
 * from each row. A viewer who may not see the records gets a notice instead.
 */
const CompletionReviewSection: React.FC<CompletionReviewSectionProps> = ({
  userId,
  enrollments,
}) => {
  const { t } = useTranslation()
  const statusLabel = useStatusLabel()
  const query = useQuery({
    ...getUserSuspectedCheatersOptions({ path: { user_id: userId } }),
  })

  const isReviewStateHidden = useIsReviewStateHidden(userId)

  const courseName = (courseId: string): string =>
    enrollments.find((e) => e.course_id === courseId)?.course.name ?? t("unknown-course")

  return (
    <QueryResult query={query} treatEmptyAsData>
      {(records: UserSuspectedCheaterInfo[]) => {
        if (isReviewStateHidden) {
          return (
            <>
              <h2 className={sectionHeadingCss}>{t("completion-review")}</h2>
              <p className={explanationCss}>{t("completion-review-hidden")}</p>
            </>
          )
        }
        if (records.length === 0) {
          return null
        }
        return (
          <>
            <h2 className={sectionHeadingCss}>{t("completion-review")}</h2>
            <p className={explanationCss}>{t("completion-review-explanation")}</p>
            {records.map((record) => {
              const durationSeconds = record.total_duration_seconds ?? 0
              const percent = ratioPercent(durationSeconds, record.threshold_seconds)
              const valueLabel = t("duration-of-threshold", {
                hours: toHours(durationSeconds),
                threshold: toHours(record.threshold_seconds),
                percent,
              })
              return (
                <div className={rowCss} key={record.course_id}>
                  <div className={courseCss}>
                    <div className={courseHeadCss}>
                      <Link
                        className={courseLinkCss}
                        href={manageCourseOtherCheatersSuspectedRoute(record.course_id)}
                      >
                        {courseName(record.course_id)}
                      </Link>
                      <Badge tone={STATUS_TONE[record.status]}>{statusLabel(record.status)}</Badge>
                    </div>
                    <span className={metaCss}>
                      {t("points-value", { points: record.total_points })}
                      {SENTENCE_SEPARATOR}
                      {t("first-flagged-on", {
                        date: dateToString(new Date(record.first_flagged_at)),
                      })}
                    </span>
                  </div>
                  <div className={meterWrapCss}>
                    <span className={meterValueCss}>{valueLabel}</span>
                    <Meter
                      label={t("duration-vs-threshold-label", {
                        course: courseName(record.course_id),
                      })}
                      value={durationSeconds}
                      maxValue={record.threshold_seconds}
                      threshold={record.threshold_seconds}
                      tone={STATUS_TONE[record.status]}
                      valueLabel={valueLabel}
                      showLabel={false}
                    />
                  </div>
                </div>
              )
            })}
          </>
        )
      }}
    </QueryResult>
  )
}

export default CompletionReviewSection
