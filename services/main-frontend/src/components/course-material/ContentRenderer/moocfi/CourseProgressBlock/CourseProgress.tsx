"use client"

import { css } from "@emotion/css"
import React, { useMemo, useState } from "react"
import { useTranslation } from "react-i18next"

import type { CourseInstanceLocation } from "@/components/course-progress/PointsBreakdownDialog"
import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"
import type { ChapterLockResolver } from "@/hooks/course-material/useChapterAvailability"
import { chapterStandingsById } from "@/hooks/course-material/useOwnCourseProgress"

import CourseModuleProgressBars from "./CourseModuleProgressBars"
import TempAccordionItem from "./TempAccordionItem"

export interface CourseProgressProps {
  userCourseProgress: UserCourseProgress[]
  /** `null` leaves out the buttons that list every exercise. */
  courseInstanceLocation: CourseInstanceLocation | null
  courseId: string | null
  /** Defaults to every chapter open. */
  lockAvailabilityOf?: ChapterLockResolver["lockAvailabilityOf"]
}

const ALL_OPEN: ChapterLockResolver["lockAvailabilityOf"] = () => "open"

const CourseProgress: React.FC<React.PropsWithChildren<CourseProgressProps>> = ({
  userCourseProgress,
  courseInstanceLocation,
  courseId,
  lockAvailabilityOf = ALL_OPEN,
}) => {
  const [openedModule, setOpenedModule] = useState(0)
  const { t } = useTranslation()
  const standings = useMemo(() => chapterStandingsById(userCourseProgress), [userCourseProgress])

  const handleAccordionToggle = (sourceId: number) => {
    setOpenedModule((prev) => (prev !== sourceId ? sourceId : -1))
  }

  return (
    <>
      <h2
        className={css`
          font-size: clamp(30px, 3.5vw, 46px);
          margin: 1rem;
          font-weight: 700;
          color: #1a2333;
          text-align: center;
          opacity: 0.9;
        `}
      >
        {t("track-your-progress")}
      </h2>
      {userCourseProgress
        .toSorted((a, b) => a.course_module_order_number - b.course_module_order_number)
        .map((courseModuleProgress) => (
          <TempAccordionItem
            onClick={() => handleAccordionToggle(courseModuleProgress.course_module_order_number)}
            open={openedModule === courseModuleProgress.course_module_order_number}
            title={courseModuleProgress.course_module_name}
            key={courseModuleProgress.course_module_id}
          >
            <CourseModuleProgressBars
              courseModuleProgress={courseModuleProgress}
              courseInstanceLocation={courseInstanceLocation}
              courseId={courseId}
              lockAvailabilityOf={lockAvailabilityOf}
              standings={standings}
            />
          </TempAccordionItem>
        ))}
    </>
  )
}

export default CourseProgress
