"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { groupBy, mapValues } from "lodash"
import React from "react"
import { useTranslation } from "react-i18next"

import MissingLanguageChips from "@/components/language-versions/MissingLanguageChips"
import { getLanguageVersionExerciseCounterpartsOptions } from "@/generated/api/@tanstack/react-query.generated"
import useCourseExercisesAndCountAnswersRequitingAttentionQuery from "@/hooks/useCourseExercisesAndCountAnswersRequitingAttentionQuery"
import { useCourseStructure } from "@/hooks/useCourseStructure"
import { numberedExerciseName, useExerciseNumbers } from "@/hooks/useExerciseNumbers"
import { baseTheme, fontWeights, monospaceFont, primaryFont } from "@/shared-module/common/styles"
import { compareExercisesOnPage } from "@/shared-module/common/utils/exerciseNumbers"
import {
  exerciseAnswersRequiringAttentionRoute,
  exerciseSubmissionsRoute,
} from "@/shared-module/common/utils/routes"
import { QueryResults, Link } from "@/shared-module/components"

export interface ExerciseListProps {
  courseId: string
}

const ExerciseList: React.FC<React.PropsWithChildren<ExerciseListProps>> = ({ courseId }) => {
  const { t } = useTranslation()
  const counterparts = useQuery(
    getLanguageVersionExerciseCounterpartsOptions({
      path: { course_id: courseId },
    }),
  )
  const hasOtherLanguageVersions = (counterparts.data?.language_codes.length ?? 0) > 0
  const getCourseExercises = useCourseExercisesAndCountAnswersRequitingAttentionQuery(courseId)
  const courseStructure = useCourseStructure(courseId)
  const exerciseNumber = useExerciseNumbers(courseId)

  return (
    <QueryResults
      queries={[courseStructure, getCourseExercises] as const}
      treatEmptyAsData
      renderData={([structure, courseExercises]) => {
        const pageByChapterId = mapValues(
          groupBy(structure.pages, (page) => page.chapter_id),
          (value) => value,
        )

        const chapters = structure.chapters.toSorted((a, b) => a.chapter_number - b.chapter_number)

        return (
          <ul
            className={css`
              padding: 0;
              list-style-type: none;
            `}
          >
            {chapters.map((chapter) => (
              <li key={chapter.id}>
                <h2
                  className={css`
                    font-style: normal;
                    font-weight: ${fontWeights.semibold};
                    font-size: 22px;
                    line-height: 100%;
                    margin-top: 2rem;
                    color: ${baseTheme.colors.primary[200]};
                  `}
                >
                  {chapter.name}
                </h2>
                <ul
                  className={css`
                    padding: 0;
                    list-style-type: none;
                  `}
                >
                  {(pageByChapterId[chapter.id] ?? [])
                    .toSorted((page1, page2) => page1.order_number - page2.order_number)
                    .map((page) => (
                      <li
                        key={page.id}
                        data-testid="exercise-row"
                        className={css`
                          &:not(:has(ul li)) div {
                            border-bottom-right-radius: 4px;
                            border-bottom-left-radius: 4px;
                          }
                        `}
                      >
                        <div
                          className={css`
                            box-sizing: border-box;
                            background-color: #f7f8f9;
                            border: 2px solid #e1e3e5;
                            margin-top: 20px;
                            padding: 0.8rem 1.25rem;
                            display: flex;
                            align-items: center;
                            justify-content: space-between;
                            border-top-right-radius: 4px;
                            border-top-left-radius: 4px;
                          `}
                        >
                          <h3
                            className={css`
                              font-family: ${primaryFont};
                              font-size: 16px;
                              font-weight: ${fontWeights.semibold};
                              line-height: 160%;
                            `}
                          >
                            {page.title}
                          </h3>
                          <p
                            className={css`
                              font-weight: ${fontWeights.semibold};
                              font-size: 14px;
                              line-height: 24px;
                              text-transform: uppercase;
                              color: ${baseTheme.colors.green[600]};
                            `}
                          >
                            {t("page-number", { "page-number": page.order_number + 1 })}
                          </p>
                        </div>
                        <ul
                          className={css`
                            padding: 0;
                            list-style-type: none;
                            li:last-of-type {
                              border-bottom-right-radius: 4px;
                              border-bottom-left-radius: 4px;
                              border-bottom: 2px solid #e1e3e5;
                            }
                            li:nth-child(even) {
                              border-right: 2px solid #e1e3e5;
                              border-left: 2px solid #e1e3e5;
                            }
                            li:nth-child(odd) {
                              &:first-of-type {
                                border-top: none !important;
                              }
                              border: 2px solid #e1e3e5;
                            }
                          `}
                        >
                          {courseExercises
                            .filter((ex) => ex.page_id === page.id)
                            .toSorted(compareExercisesOnPage)
                            .map((exercise) => (
                              <li
                                key={exercise.id}
                                className={css`
                                  padding: 0.8rem;
                                  padding-left: 1.25rem;
                                  display: flex;
                                  align-items: center;
                                  gap: 22px;
                                  a:link,
                                  a:visited {
                                    text-decoration: none;
                                    color: ${baseTheme.colors.gray[600]};
                                  }
                                `}
                              >
                                <div
                                  className={css`
                                    font-family: ${primaryFont};
                                    font-style: normal;
                                    font-weight: 400;
                                    font-size: 18px;
                                    line-height: 160%;
                                  `}
                                >
                                  <Link href={exerciseSubmissionsRoute(exercise.id)}>
                                    {numberedExerciseName(
                                      exerciseNumber(exercise.id),
                                      exercise.name,
                                    )}{" "}
                                    {exercise.count}
                                  </Link>
                                </div>
                                <div>
                                  {exercise.count !== null && (
                                    <Link
                                      className={css`
                                        font-family: ${monospaceFont};
                                        font-style: normal;
                                        font-weight: ${fontWeights.normal};
                                        font-size: 15px;
                                        line-height: 22px;
                                        color: #1a2333;
                                        background: #ebd7d3;
                                        border-radius: 100px;
                                        padding: 3px 16px 5px;
                                      `}
                                      href={exerciseAnswersRequiringAttentionRoute(exercise.id)}
                                    >
                                      {t("link-view-answers-requiring-attention")}
                                    </Link>
                                  )}
                                </div>
                                {hasOtherLanguageVersions && (
                                  <MissingLanguageChips
                                    courseId={courseId}
                                    languageCodes={
                                      counterparts.data?.missing_language_codes_by_exercise_id[
                                        exercise.id
                                      ] ?? []
                                    }
                                  />
                                )}
                              </li>
                            ))}
                        </ul>
                      </li>
                    ))}
                </ul>
              </li>
            ))}
          </ul>
        )
      }}
    />
  )
}

export default ExerciseList
