"use client"

import { css, cx } from "@emotion/css"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import CourseActivityTimeline from "@/components/CourseActivityTimeline"
import { TIME_COMPACT, TIME_DATE, TONE } from "@/components/credit-registration/constants"
import { noteCss, subsectionCss } from "@/components/credit-registration/styles"
import type { CourseEnrollmentInfo } from "@/generated/api/types.generated"
import ietfLanguageTagToHumanReadableName from "@/shared-module/common/utils/ietfLanguageTagToHumanReadableName"
import { formatNumber } from "@/shared-module/common/utils/numbers"
import { courseUserStatusSummaryRoute } from "@/shared-module/common/utils/routes"
import {
  Badge,
  DescriptionList,
  Disclosure,
  ErrorNotice,
  Link,
  METER_KIND,
  MeterInline,
  RelativeTime,
} from "@/shared-module/components"

import {
  completedModuleCount,
  completedModuleCourseCodes,
  registeredCredits,
} from "../lib/completions"
import {
  registrationsByModuleId,
  tallyRegistrations,
  type UserCreditRegistrations,
} from "../lib/creditRegistrations"
import { courseSpan } from "../lib/violinDensity"
import ModuleCompletionsTable from "./ModuleCompletionsTable"
import { NARROW, narrowFieldListCss } from "./narrowLayout"

export interface CourseEnrollmentCardProps {
  enrollment: CourseEnrollmentInfo
  userId: string
  registrations: UserCreditRegistrations
  expanded: boolean
  onExpandedChange: (expanded: boolean) => void
}

const LAYOUT_ROW = "row" as const
const SIZE_COMPACT = "compact" as const
const CHEVRON_FIRST_LINE = "first-line" as const
const DENSITY_COMPACT = "compact" as const

const headerCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: var(--space-3) var(--space-4-5);
`

const identityCss = css`
  display: grid;
  flex: 1 1 14rem;
  gap: var(--space-1);
  min-width: 0;
`

const titleRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2) var(--space-3);
`

const courseNameCss = css`
  font-weight: 600;
  color: var(--color-gray-700);
`

const quietCss = css`
  font-weight: 400;
`

// Fixed columns, so the facts of every card in the list line up under each other.
const factsCss = css`
  display: grid;
  grid-template-columns: 11rem 9rem 10rem;
  gap: var(--space-3) var(--space-4);
  font-weight: 400;

  ${NARROW} {
    flex: 1 1 100%;
    grid-template-columns: repeat(2, minmax(0, 1fr));

    & > span {
      grid-column: auto;
    }
  }
`

const factCss = css`
  display: grid;
  align-content: start;
  min-width: 0;
`

const factColumnCss = [1, 2, 3].map(
  (column) => css`
    grid-column: ${column};
  `,
)

const factLabelCss = css`
  color: var(--color-gray-500);
  font-size: var(--font-size-0);
  font-weight: 500;
`

const factValueCss = css`
  color: var(--color-gray-700);
  font-size: var(--font-size-1);
`

// The per-course timeline holds an echarts canvas and a raw-data table, both wider than a phone; a
// grid item's `min-width: auto` would let either widen the page instead of scrolling.
const timelineFrameCss = css`
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
`

/** A labeled value in the card's header, aligned with the same fact on the other cards. */
const HeaderFact: React.FC<{ column: 0 | 1 | 2; label: string; children: React.ReactNode }> = ({
  column,
  label,
  children,
}) => (
  <span className={cx(factCss, factColumnCss[column])}>
    <span className={factLabelCss}>{label}</span>
    <span className={factValueCss}>{children}</span>
  </span>
)

/**
 * One course a student is enrolled in.
 *
 * The collapsed row has to be enough to tell the courses the student worked in from the ones they
 * only signed up for, so progress, last activity and the state of the credits are all in the
 * trigger; the per-module detail and the activity chart only load once it is opened.
 */
const CourseEnrollmentCard: React.FC<CourseEnrollmentCardProps> = ({
  enrollment,
  userId,
  registrations,
  expanded,
  onExpandedChange,
}) => {
  const { t, i18n } = useTranslation()

  const totalModules = enrollment.course_modules.length
  const completedModules = completedModuleCount(enrollment)
  const reviewCount = enrollment.course_module_completions_needing_review
  const isComplete = totalModules > 0 && completedModules >= totalModules
  const courseCodes = completedModuleCourseCodes(
    enrollment.course_modules,
    enrollment.course_module_completions,
  )

  const registrationByModuleId = useMemo(
    () => registrationsByModuleId(registrations, enrollment.course_id),
    [registrations, enrollment.course_id],
  )
  const registrationError = registrations.errorByCourseId.get(enrollment.course_id)
  const failedCount = registrationByModuleId
    ? tallyRegistrations(registrationByModuleId.values()).failed
    : 0
  const credits = registrationByModuleId
    ? registeredCredits(
        enrollment.course_modules,
        enrollment.course_module_completions,
        registrationByModuleId,
      )
    : null

  const { lastActivityMs, hasActivity } = courseSpan(enrollment)

  const title = (
    <span className={headerCss}>
      <span className={identityCss}>
        <span className={titleRowCss}>
          <span className={courseNameCss}>{enrollment.course.name}</span>
          {failedCount > 0 ? (
            <Badge tone={TONE.DANGER}>
              {t("credit-registration-count-failed", { count: failedCount })}
            </Badge>
          ) : null}
          {reviewCount > 0 ? (
            <Badge tone={TONE.WARNING}>{t("awaiting-review-count", { count: reviewCount })}</Badge>
          ) : null}
          {enrollment.is_current ? null : (
            <Badge tone={TONE.NEUTRAL}>{t("badge-not-current-version")}</Badge>
          )}
        </span>
        {courseCodes.length > 0 && (
          <span className={cx(noteCss, quietCss)}>{courseCodes.join(", ")}</span>
        )}
        {!enrollment.is_current && (
          <span className={cx(noteCss, quietCss)}>{t("not-current-version-explanation")}</span>
        )}
      </span>
      <span className={factsCss}>
        {totalModules > 0 && (
          <HeaderFact column={0} label={t("label-modules-completed")}>
            <MeterInline
              kind={METER_KIND.PROGRESS}
              label={t("modules-completed-of-total", {
                completed: completedModules,
                total: totalModules,
              })}
              valueText={t("modules-completed-fraction", {
                completed: completedModules,
                total: totalModules,
              })}
              value={completedModules}
              maxValue={totalModules}
              tone={isComplete ? TONE.SUCCESS : TONE.NEUTRAL}
            />
          </HeaderFact>
        )}
        {credits && (
          <HeaderFact column={1} label={t("label-registered-in-sisu")}>
            {credits.registrable > 0
              ? t("credits-registered-of-total", {
                  registered: formatNumber(credits.registered, i18n.language),
                  total: formatNumber(credits.registrable, i18n.language),
                })
              : t("not-eligible")}
          </HeaderFact>
        )}
        <HeaderFact column={2} label={t("label-last-active")}>
          {hasActivity ? (
            <RelativeTime at={new Date(lastActivityMs).toISOString()} absoluteTime={TIME_COMPACT} />
          ) : (
            t("no-activity-yet")
          )}
        </HeaderFact>
      </span>
    </span>
  )

  return (
    <div data-testid="course-status-card">
      <Disclosure
        title={title}
        chevronAlign={CHEVRON_FIRST_LINE}
        expanded={expanded}
        onExpandedChange={onExpandedChange}
      >
        <div className={subsectionCss}>
          <DescriptionList
            layout={LAYOUT_ROW}
            size={SIZE_COMPACT}
            className={narrowFieldListCss}
            items={[
              {
                label: t("label-enrolled"),
                value: <RelativeTime at={enrollment.first_enrolled_at} absoluteTime={TIME_DATE} />,
              },
              {
                label: t("course-language"),
                value: ietfLanguageTagToHumanReadableName(
                  enrollment.course.language_code,
                  i18n.language,
                ),
              },
              { label: t("label-slug"), value: enrollment.course.slug },
            ]}
          />
          {registrationError !== undefined && (
            <ErrorNotice error={registrationError} density={DENSITY_COMPACT} />
          )}
          <ModuleCompletionsTable
            enrollment={enrollment}
            registrationByModuleId={registrationByModuleId}
          />
          <div className={timelineFrameCss}>
            <CourseActivityTimeline courseId={enrollment.course_id} userId={userId} />
          </div>
          <div>
            <Link href={courseUserStatusSummaryRoute(enrollment.course_id, userId)}>
              {t("course-status-summary")}
            </Link>
          </div>
        </div>
      </Disclosure>
    </div>
  )
}

export default CourseEnrollmentCard
