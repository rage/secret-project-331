"use client"

import { useQuery } from "@tanstack/react-query"
import { useParams } from "next/navigation"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { useRegisterBreadcrumbs } from "@/components/breadcrumbs/useRegisterBreadcrumbs"
import { getUserCourseEnrollmentsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { CourseEnrollmentInfo, UserDetail } from "@/generated/api/types.generated"
import useStudentNumbers from "@/hooks/useStudentNumbers"
import {
  extractUserDetail,
  formatUserName,
  isUserDetailsNotFound,
  useUserDetails,
} from "@/hooks/useUserDetails"
import OnlyRenderIfPermissions from "@/shared-module/common/components/OnlyRenderIfPermissions"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { searchUsersRoute } from "@/shared-module/common/utils/routes"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Button,
  ErrorNotice,
  QueryResults,
  Stack,
  sectionHeadingCss,
} from "@/shared-module/components"

import ActivityTimeline from "./components/ActivityTimeline"
import CompletionReviewBanner from "./components/CompletionReviewBanner"
import CompletionReviewSection from "./components/CompletionReviewSection"
import CourseEnrollmentsSection from "./components/CourseEnrollmentsSection"
import ExerciseResetLogSection from "./components/ExerciseResetLogSection"
import UserIdentityHeader from "./components/UserIdentityHeader"
import UserStatBar from "./components/UserStatBar"
import { studentNumberFrom, useUserCreditRegistrations } from "./lib/creditRegistrations"

const COMPLETION_REVIEW_ID = "completion-review"

const UserPage: React.FC = () => {
  const { t } = useTranslation()
  const { id } = useParams<{ id: string }>()

  const courseEnrollmentsQuery = useQuery({
    ...getUserCourseEnrollmentsOptions({ path: { user_id: id } }),
  })

  const courseIds = courseEnrollmentsQuery.data?.course_enrollments.map((e) => e.course_id) ?? null

  const userDetailsQuery = useUserDetails(courseIds, id)
  const userDetail = userDetailsQuery.data ? extractUserDetail(userDetailsQuery.data) : null
  // Use the user's name (not their email) as the title so no PII lands in document.title or the
  // screen-reader route announcement; fall back to a generic label while details load / are absent.
  const userDisplayName = formatUserName(userDetail)
  usePageTitle(userDisplayName || t("header-user-details"))

  const crumbs = useMemo(
    () => [
      { isLoading: false as const, label: t("users"), href: searchUsersRoute() },
      { isLoading: false as const, label: userDisplayName || t("header-user-details") },
    ],
    [t, userDisplayName],
  )
  useRegisterBreadcrumbs({ key: `user:${id}`, order: 20, crumbs })

  return (
    <QueryResults
      queries={[courseEnrollmentsQuery, userDetailsQuery] as const}
      emptyFallback={
        <div>
          <ErrorNotice
            error={t("label-error-loading", { ns: "errors" })}
            context={t("label-user-details-query-returned-no-data")}
          />
          <Button
            variant="primary"
            onClick={() => {
              void userDetailsQuery.refetch()
            }}
          >
            {t("button-text-try-again")}
          </Button>
        </div>
      }
      renderData={([enrollmentsResult, userDetailsResult]) => (
        <UserPageContent
          userId={id}
          userDetails={extractUserDetail(userDetailsResult)}
          userDetailsNotFound={isUserDetailsNotFound(userDetailsResult)}
          enrollments={enrollmentsResult.course_enrollments}
        />
      )}
    />
  )
}

interface UserPageContentProps {
  userId: string
  userDetails: UserDetail | null
  userDetailsNotFound: boolean
  enrollments: CourseEnrollmentInfo[]
}

/**
 * The page body once the enrolments are known.
 *
 * Split from `UserPage` only so the credit registrations, which are fetched per enrolled course,
 * can be loaded by a hook rather than inside the query frame's render callback.
 */
const UserPageContent: React.FC<UserPageContentProps> = ({
  userId,
  userDetails,
  userDetailsNotFound,
  enrollments,
}) => {
  const { t } = useTranslation()
  const registrations = useUserCreditRegistrations(userId, enrollments)
  const linkedStudentNumbers = useStudentNumbers([userId]).studentNumbers

  return (
    <Stack gap="xl">
      <UserIdentityHeader
        userId={userId}
        userDetails={userDetails}
        userDetailsNotFound={userDetailsNotFound}
        studentNumber={studentNumberFrom(registrations, linkedStudentNumbers, userId)}
      />
      <CompletionReviewBanner enrollments={enrollments} targetId={COMPLETION_REVIEW_ID} />
      <UserStatBar enrollments={enrollments} registrations={registrations} />
      {enrollments.length > 0 ? (
        <Stack as="section">
          <h2 className={sectionHeadingCss}>{t("user-activity")}</h2>
          <ActivityTimeline enrollments={enrollments} />
        </Stack>
      ) : null}
      {/* Unconditional, unlike the sections around it: CompletionReviewBanner links to this id,
          and has to land somewhere even before the section's own query resolves. The heading is
          the section's own, so an account with nothing to review leaves only the anchor. */}
      <Stack as="section" id={COMPLETION_REVIEW_ID}>
        <CompletionReviewSection userId={userId} enrollments={enrollments} />
      </Stack>
      <Stack as="section">
        <h2 className={sectionHeadingCss}>{t("header-course-enrollments")}</h2>
        <CourseEnrollmentsSection
          enrollments={enrollments}
          userId={userId}
          registrations={registrations}
        />
      </Stack>
      <OnlyRenderIfPermissions action={{ type: "teach" }} resource={{ type: "global_permissions" }}>
        <Stack as="section">
          <h2 className={sectionHeadingCss}>{t("label-exercise-reset-log")}</h2>
          <ExerciseResetLogSection userId={userId} />
        </Stack>
      </OnlyRenderIfPermissions>
    </Stack>
  )
}

export default withErrorBoundary(withSignedIn(UserPage))
