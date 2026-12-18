"use client"

import { useAtomValue } from "jotai"
import { useContext } from "react"
import { useTranslation } from "react-i18next"

import { useChapterAvailability } from "@/hooks/course-material/useChapterAvailability"
import { useOwnCourseProgress } from "@/hooks/course-material/useOwnCourseProgress"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { Infobox, LoadingRegion, QueryResult } from "@/shared-module/components"
import { courseMaterialAtom } from "@/state/course-material"

import type { BlockRendererProps } from "../.."
import CourseProgress from "./CourseProgress"

const CourseProgressBlock: React.FC<React.PropsWithChildren<BlockRendererProps<unknown>>> = () => {
  const { t } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const courseInstanceId = courseMaterialState.instance?.id
  const loginStateContext = useContext(LoginStateContext)
  const getUserCourseProgress = useOwnCourseProgress(courseInstanceId)
  const course = courseMaterialState.course
  const isLockingEnabled = course?.chapter_locking_enabled === true
  const { locksQuery, lockAvailabilityOf } = useChapterAvailability(course?.id, isLockingEnabled)

  if (courseMaterialState.status !== "ready" || loginStateContext.isLoading) {
    return <LoadingRegion />
  }
  if (!loginStateContext.signedIn) {
    return <Infobox>{t("please-log-in-to-see-your-progress")}</Infobox>
  }
  if (!courseMaterialState.instance) {
    return <div>{t("select-course-version-to-see-your-progress")}</div>
  }
  const organizationSlug = courseMaterialState.organization?.slug
  const courseSlug = courseMaterialState.course?.slug
  const courseId = courseMaterialState.course?.id
  const courseInstanceLocation =
    organizationSlug && courseSlug && courseId
      ? {
          courseId,
          courseInstanceId: courseMaterialState.instance.id,
          organizationSlug,
          courseSlug,
        }
      : null

  const renderProgress = () => (
    <QueryResult
      query={getUserCourseProgress}
      emptyFallback={
        <CourseProgress
          userCourseProgress={[]}
          courseInstanceLocation={courseInstanceLocation}
          courseId={courseMaterialState.course?.id ?? null}
        />
      }
    >
      {(data) => (
        <CourseProgress
          userCourseProgress={data}
          courseInstanceLocation={courseInstanceLocation}
          courseId={courseMaterialState.course?.id ?? null}
          lockAvailabilityOf={lockAvailabilityOf}
        />
      )}
    </QueryResult>
  )

  if (!isLockingEnabled) {
    return renderProgress()
  }
  return (
    <QueryResult query={locksQuery} treatEmptyAsData>
      {() => renderProgress()}
    </QueryResult>
  )
}

export default withErrorBoundary(CourseProgressBlock)
