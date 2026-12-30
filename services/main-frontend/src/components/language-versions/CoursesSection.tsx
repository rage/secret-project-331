"use client"

import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import type { LanguageVersionCourse } from "@/generated/api/types.generated"
import { manageCourseByIdRoute } from "@/shared-module/common/utils/routes"
import { Button, LanguageChip, Link, Table } from "@/shared-module/components"

import { ALIGN_END, RESPONSIVE_STACK } from "./constants"
import JoinCourseDialog from "./JoinCourseDialog"
import type { LanguageVersionToolMode } from "./LanguageVersionTool"
import {
  courseContentText,
  hasStudents,
  headActionsCss,
  leadCss,
  mutedCss,
  orderCourses,
  sectionCss,
  sectionHeadCss,
  studentCountText,
  useReadOnlyReason,
} from "./shared"
import SplitCourseDialog from "./SplitCourseDialog"

const COLUMN_ID = {
  LANGUAGE: "language",
  COURSE: "course",
  CONTENT: "content",
  STUDENTS: "students",
  ACTIONS: "actions",
} as const

interface Props {
  courseId: string
  mode: LanguageVersionToolMode
  courses: LanguageVersionCourse[]
  /** Extra buttons beside the add button, e.g. creating a new language version. */
  extraActions?: React.ReactNode
  /**
   * Replaces the add dialog while the course has no other language versions, so the first course
   * is added in the flow that also links pages and exercises.
   */
  onAddFirstVersion: () => void
  /** Called after a course joined, so the tool can offer to link its pages and exercises. */
  onJoined: (joinedCourseId: string) => void
}

/** The courses of the language versions, with joining and removing courses. */
const CoursesSection: React.FC<Props> = ({
  courseId,
  mode,
  courses,
  extraActions,
  onAddFirstVersion,
  onJoined,
}) => {
  const { t } = useTranslation()
  const [isJoinOpen, setIsJoinOpen] = useState(false)
  const [splitCourseId, setSplitCourseId] = useState<string | null>(null)
  const headingId = React.useId()
  const readOnlyReason = useReadOnlyReason()

  return (
    <section className={sectionCss}>
      <div className={sectionHeadCss}>
        <h2 id={headingId}>{t("language-versions-courses-heading")}</h2>
        <div className={headActionsCss}>
          {extraActions}
          <Button
            variant="secondary"
            size="medium"
            disabledReason={readOnlyReason}
            onPress={() => (courses.length > 1 ? setIsJoinOpen(true) : onAddFirstVersion())}
          >
            {t("language-versions-add-existing-course")}
          </Button>
        </div>
      </div>
      <p className={leadCss}>
        {courses.length > 1
          ? t("language-versions-courses-lead")
          : t("language-versions-courses-lead-single")}
      </p>
      <Table
        labelledBy={headingId}
        rows={orderCourses(courses, courseId)}
        rowKey={(course) => course.id}
        responsive={RESPONSIVE_STACK}
        columns={[
          {
            id: COLUMN_ID.LANGUAGE,
            header: t("language-versions-column-language"),
            cell: ({ row }) => <LanguageChip code={row.original.language_code} />,
            meta: { nowrap: true },
          },
          {
            id: COLUMN_ID.COURSE,
            header: t("language-versions-column-course"),
            cell: ({ row }) => (
              <>
                <Link href={manageCourseByIdRoute(row.original.id)}>{row.original.name}</Link>
                {row.original.id === courseId && (
                  <span className={mutedCss}> {t("language-versions-this-course")}</span>
                )}
              </>
            ),
            meta: { grow: true },
          },
          {
            id: COLUMN_ID.CONTENT,
            header: t("language-versions-column-content"),
            cell: ({ row }) => courseContentText(t, row.original),
            meta: { nowrap: true },
          },
          {
            id: COLUMN_ID.STUDENTS,
            header: t("language-versions-column-students"),
            cell: ({ row }) => (
              <span className={hasStudents(row.original) ? undefined : mutedCss}>
                {studentCountText(t, row.original)}
              </span>
            ),
            meta: { nowrap: true },
          },
          {
            id: COLUMN_ID.ACTIONS,
            header: () => <span className={mutedCss}>{t("language-versions-column-actions")}</span>,
            cell: ({ row }) =>
              row.original.id === courseId ? null : (
                <Button
                  variant="secondary"
                  size="small"
                  aria-label={t("language-versions-remove-course-aria", {
                    name: row.original.name,
                  })}
                  disabledReason={readOnlyReason}
                  onPress={() => setSplitCourseId(row.original.id)}
                >
                  {t("language-versions-remove")}
                </Button>
              ),
            meta: { align: ALIGN_END },
          },
        ]}
      />
      <JoinCourseDialog
        courseId={courseId}
        mode={mode}
        courses={courses}
        open={isJoinOpen}
        onClose={() => setIsJoinOpen(false)}
        onJoined={(joinedCourseId) => {
          setIsJoinOpen(false)
          onJoined(joinedCourseId)
        }}
      />
      <SplitCourseDialog
        courseId={courseId}
        splitCourseId={splitCourseId}
        onClose={() => setSplitCourseId(null)}
      />
    </section>
  )
}

export default CoursesSection
