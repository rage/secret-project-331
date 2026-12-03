"use client"

import { css } from "@emotion/css"
import React, { useMemo, useState } from "react"
import { useTranslation } from "react-i18next"

import {
  CHAPTER_AVAILABILITY,
  type ChapterAvailability,
} from "@/components/course-progress/chapterRowText"
import type { CourseInstanceLocation } from "@/components/course-progress/PointsBreakdownDialog"
import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"
import { chapterStandingsById } from "@/hooks/course-material/useUserCourseProgress"

import CourseModuleProgressBars from "./CourseModuleProgressBars"
import TempAccordionItem from "./TempAccordionItem"

export interface CourseProgressProps {
  userCourseProgress: UserCourseProgress[]
  /** `null` leaves out the buttons that list every exercise. */
  courseInstanceLocation: CourseInstanceLocation | null
  availabilityByChapterId?: ReadonlyMap<string, ChapterAvailability>
  /** For chapters missing from `availabilityByChapterId`; defaults to open. */
  missingAvailability?: ChapterAvailability
}

const ALL_OPEN: ReadonlyMap<string, ChapterAvailability> = new Map()

const CourseProgress: React.FC<React.PropsWithChildren<CourseProgressProps>> = ({
  userCourseProgress,
  courseInstanceLocation,
  availabilityByChapterId = ALL_OPEN,
  missingAvailability = CHAPTER_AVAILABILITY.OPEN,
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
              availabilityByChapterId={availabilityByChapterId}
              missingAvailability={missingAvailability}
              standings={standings}
            />
          </TempAccordionItem>
        ))}
    </>
  )
}

export default CourseProgress
