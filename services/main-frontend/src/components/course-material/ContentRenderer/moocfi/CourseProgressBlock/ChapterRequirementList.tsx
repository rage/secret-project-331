"use client"

import { css } from "@emotion/css"
import { CheckCircle } from "@vectopus/atlas-icons-react"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import {
  describeChapterRequirement,
  describeModuleChapterRequirement,
} from "@/components/course-progress/progressText"
import RequirementBar from "@/components/course-progress/RequirementBar"
import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"
import { baseTheme, headingFont } from "@/shared-module/common/styles"

const ICON_SIZE = 16

/** A per-chapter module's standing: how many chapters meet the requirement, and each chapter. */
const ChapterRequirementList: React.FC<{ courseModuleProgress: UserCourseProgress }> = ({
  courseModuleProgress,
}) => {
  const { t, i18n } = useTranslation()
  const headingId = useId()
  if (
    courseModuleProgress.requirement_scope !== "per_chapter" ||
    courseModuleProgress.chapters_with_requirement === 0
  ) {
    return null
  }
  const requirement = describeModuleChapterRequirement(
    courseModuleProgress,
    t,
    i18n.language,
    courseModuleProgress.completion_method === "by_exam",
  )
  const chapters = courseModuleProgress.chapters.filter(
    (chapter) =>
      (chapter.score_required ?? null) !== null || (chapter.attempted_required ?? null) !== null,
  )

  return (
    <section
      aria-labelledby={headingId}
      className={css`
        text-align: left;
        max-width: 40rem;
        margin: 0 auto 2rem auto;
      `}
    >
      <h3
        id={headingId}
        className={css`
          font-family: ${headingFont};
          font-size: 1.25rem;
          font-weight: 600;
          color: ${baseTheme.colors.gray[700]};
          margin: 0 0 0.5rem 0;
        `}
      >
        {t("chapter-requirement-headline", {
          met: courseModuleProgress.chapters_meeting_requirement,
          count: courseModuleProgress.chapters_with_requirement,
        })}
      </h3>
      {requirement && (
        <p
          className={css`
            margin: 0 0 1rem 0;
            color: ${baseTheme.colors.gray[600]};
          `}
        >
          {requirement}
        </p>
      )}
      <ol
        className={css`
          list-style: none;
          margin: 0;
          padding: 0;
          display: grid;
          gap: 1rem;
        `}
      >
        {chapters.map((chapter) => {
          const status = describeChapterRequirement(chapter, t, i18n.language)
          const pointsRequired = chapter.score_required ?? null
          return (
            <li
              key={chapter.chapter_id}
              className={css`
                display: grid;
                gap: 0.375rem;
              `}
            >
              <span
                className={css`
                  font-weight: 600;
                  color: ${baseTheme.colors.gray[700]};
                `}
              >
                {t("chapter-chapter-number-chapter-name", {
                  chapterNumber: chapter.chapter_number,
                  chapterName: chapter.chapter_name,
                })}
              </span>
              {pointsRequired !== null && chapter.score_maximum > 0 && (
                <RequirementBar
                  given={chapter.score_given}
                  max={chapter.score_maximum}
                  required={pointsRequired}
                  trackColor={baseTheme.colors.green[100]}
                  fillColor={baseTheme.colors.green[600]}
                />
              )}
              <span
                className={css`
                  display: inline-flex;
                  align-items: center;
                  gap: 0.375rem;
                  color: ${status.isMet ? baseTheme.colors.green[700] : baseTheme.colors.gray[700]};
                `}
              >
                {status.isMet && <CheckCircle size={ICON_SIZE} aria-hidden />}
                {status.texts.join(" ")}
              </span>
              {!status.isMet && chapter.pending_review_count > 0 && (
                <span
                  className={css`
                    color: ${baseTheme.colors.gray[600]};
                    font-size: 0.875rem;
                  `}
                >
                  {t("chapter-pending-reviews", { count: chapter.pending_review_count })}
                </span>
              )}
            </li>
          )
        })}
      </ol>
    </section>
  )
}

export default ChapterRequirementList
