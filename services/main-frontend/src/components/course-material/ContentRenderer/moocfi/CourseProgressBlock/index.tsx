"use client"

import { useAtomValue } from "jotai"
import { useContext } from "react"
import { useTranslation } from "react-i18next"

import {
  CHAPTER_AVAILABILITY,
  type ChapterAvailability,
} from "@/components/course-progress/chapterRowText"
import {
  chapterAvailabilityById,
  useUserChapterLocks,
} from "@/hooks/course-material/useUserChapterLocks"
import { useUserCourseProgress } from "@/hooks/course-material/useUserCourseProgress"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { Infobox, LoadingRegion, QueryResult } from "@/shared-module/components"
import { courseMaterialAtom } from "@/state/course-material"

import type { BlockRendererProps } from "../.."
import CourseProgress from "./CourseProgress"

const NO_AVAILABILITY: ReadonlyMap<string, ChapterAvailability> = new Map()

const CourseProgressBlock: React.FC<React.PropsWithChildren<BlockRendererProps<unknown>>> = () => {
  const { t } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const courseInstanceId = courseMaterialState.instance?.id
  const loginStateContext = useContext(LoginStateContext)
  const getUserCourseProgress = useUserCourseProgress(courseInstanceId)
  const course = courseMaterialState.course
  const getUserLocks = useUserChapterLocks(course?.chapter_locking_enabled ? course.id : null)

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
  const courseInstanceLocation =
    organizationSlug && courseSlug
      ? { courseInstanceId: courseMaterialState.instance.id, organizationSlug, courseSlug }
      : null

  const renderProgress = (
    availabilityByChapterId: ReadonlyMap<string, ChapterAvailability>,
    missingAvailability: ChapterAvailability,
  ) => (
    <QueryResult
      query={getUserCourseProgress}
      emptyFallback={
        <CourseProgress userCourseProgress={[]} courseInstanceLocation={courseInstanceLocation} />
      }
    >
      {(data) => (
        <CourseProgress
          userCourseProgress={data}
          courseInstanceLocation={courseInstanceLocation}
          availabilityByChapterId={availabilityByChapterId}
          missingAvailability={missingAvailability}
        />
      )}
    </QueryResult>
  )

  if (!course?.chapter_locking_enabled) {
    return renderProgress(NO_AVAILABILITY, CHAPTER_AVAILABILITY.OPEN)
  }
  return (
    <QueryResult query={getUserLocks} treatEmptyAsData>
      {(statuses) =>
        renderProgress(chapterAvailabilityById(statuses), CHAPTER_AVAILABILITY.NOT_OPEN)
      }
    </QueryResult>
  )
}

export default withErrorBoundary(CourseProgressBlock)
