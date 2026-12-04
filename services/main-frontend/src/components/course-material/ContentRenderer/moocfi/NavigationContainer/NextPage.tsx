"use client"

import styled from "@emotion/styled"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import { differenceInSeconds, formatDuration, parseISO } from "date-fns"
import type { TFunction } from "i18next"
import { useAtomValue } from "jotai"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { updatePageReadStatus } from "@/generated/api/sdk.generated"
import {
  getCourseMaterialChapterProgress,
  getCourseMaterialPageNavigation,
} from "@/generated/course-material-api/sdk.generated"
import type {
  PageNavigationInformation,
  UserCourseInstanceChapterProgress,
} from "@/generated/course-material-api/types.generated"
import useTime from "@/hooks/course-material/useTime"
import type { NextSectionLinkProps } from "@/shared-module/common/components/NextSectionLink"
import NextSectionLink from "@/shared-module/common/components/NextSectionLink"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { monospaceFont } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { assertNotNullOrUndefined } from "@/shared-module/common/utils/nullability"
import { dateToString } from "@/shared-module/common/utils/time"
import { QueryResult } from "@/shared-module/components"
import { materialInstanceAtom } from "@/state/course-material/selectors"
import { courseFrontPageRoute, coursePageRoute } from "@/utils/course-material/routing"

export interface NextPageProps {
  chapterId: string | null
  currentPageId: string
  courseSlug: string
  organizationSlug: string
}

const ChapterProgress = styled.div`
  background: #f4f6f8;
  padding: 1rem 1.25rem;
  display: flex;
  justify-content: space-between;
  min-height: 6rem;
  color: #1a2333;
  margin-bottom: 1rem;
  flex-direction: column;

  ${respondToOrLarger.md} {
    flex-direction: row;
  }

  p {
    margin-bottom: 0.4rem;
  }

  .progress-container {
    display: flex;
    align-items: end;
  }

  .metric {
    font-family: ${monospaceFont};
    font-size: 2rem;
    font-weight: 700;
    margin-right: 0.5rem;
    line-height: 100%;
  }

  .attempted-exercises {
    margin-right: 1.4rem;
  }

  .description {
    opacity: 80%;
    line-height: 100%;
    align-self: start;
    padding-top: 0.2rem;

    ${respondToOrLarger.md} {
      align-self: end;
    }
  }

  .answers,
  .attempted-exercises {
    display: flex;
    flex-direction: column;

    ${respondToOrLarger.md} {
      flex-direction: row;
    }
  }
`
type NextPageNavigationProps = Omit<
  NextSectionLinkProps,
  "onPageReadChange" | "isUpdatingPageReadStatus"
>

function calculatePercentage(attempted: number, total: number): string {
  if (total === 0) {
    return "0%"
  }
  return Math.round((attempted / total) * 100) + "%"
}

const NextPage: React.FC<React.PropsWithChildren<NextPageProps>> = ({
  chapterId,
  currentPageId,
  organizationSlug,
  courseSlug,
}) => {
  const { t } = useTranslation()
  const now = useTime()
  const materialInstance = useAtomValue(materialInstanceAtom)
  const courseInstanceId = materialInstance?.id
  const queryClient = useQueryClient()

  const getPageRoutingData = useQuery({
    queryKey: [`pages-${chapterId}-page-routing-data`, currentPageId],
    queryFn: (): Promise<PageNavigationInformation> =>
      getCourseMaterialPageNavigation({
        path: {
          current_page_id: currentPageId,
        },
      }),
  })

  const updatePageReadStatusMutation = useToastMutation(
    async (checked: boolean) => {
      await updatePageReadStatus({
        path: {
          page_id: currentPageId,
        },
        body: {
          page_read: checked,
        },
      })
    },
    { method: "POST", notify: true },
  )

  // Compute `shouldFetchChapterProgress` inside `useMemo`
  const shouldFetchChapterProgress = useMemo(
    () => getPageRoutingData.data?.next_page?.chapter_id !== chapterId,
    [getPageRoutingData.data, chapterId],
  )

  const getUserChapterProgress = useQuery({
    queryKey: [`course-instance-${courseInstanceId}-chapter-${chapterId}-progress`],
    queryFn: (): Promise<UserCourseInstanceChapterProgress> =>
      getCourseMaterialChapterProgress({
        path: {
          chapter_id: assertNotNullOrUndefined(chapterId),
          course_instance_id: assertNotNullOrUndefined(courseInstanceId),
        },
      }),
    enabled: shouldFetchChapterProgress && Boolean(chapterId && courseInstanceId),
  })

  const chapterProgress =
    getUserChapterProgress.isSuccess && getUserChapterProgress.data
      ? {
          maxScore: getUserChapterProgress.data.score_maximum ?? 0,
          // oxlint-disable-next-line unicorn/prefer-number-coercion -- parseFloat intended; Number() differs
          givenScore: parseFloat((getUserChapterProgress.data.score_given ?? 0).toFixed(2)),
          attemptedExercises: getUserChapterProgress.data.attempted_exercises ?? 0,
          totalExercises: getUserChapterProgress.data.total_exercises ?? 0,
        }
      : {}

  const nextPageProps = useMemo(() => {
    if (!getPageRoutingData.data) {
      return null
    }
    return deriveNextpageProps(
      t,
      getPageRoutingData.data,
      chapterId,
      now,
      organizationSlug,
      courseSlug,
      currentPageId,
    )
  }, [chapterId, courseSlug, currentPageId, getPageRoutingData.data, now, organizationSlug, t])

  return (
    <QueryResult query={getPageRoutingData}>
      {(data) => {
        if (!nextPageProps) {
          return null
        }
        return (
          // Chapter exists, but next chapter not open yet.
          <>
            {data.next_page?.chapter_id !== chapterId && (
              <ChapterProgress>
                <p>{t("chapter-progress")}</p>
                <div className="progress-container">
                  <div className="attempted-exercises">
                    <span className="metric">
                      {calculatePercentage(
                        chapterProgress.attemptedExercises ?? 0,
                        chapterProgress.totalExercises ?? 0,
                      )}
                    </span>
                    <span className="description">{t("attempted-exercises")}</span>
                  </div>
                  <div className="answers">
                    <span className="metric">
                      {chapterProgress.givenScore ?? 0}/{chapterProgress.maxScore ?? 0}
                    </span>
                    <span className="description">{t("points-label")}</span>
                  </div>
                </div>
              </ChapterProgress>
            )}
            <NextSectionLink
              {...nextPageProps}
              onPageReadChange={async (checked) => {
                await updatePageReadStatusMutation.mutateAsync(checked)

                await queryClient.invalidateQueries({
                  queryKey: [`pages-${chapterId}-page-routing-data`, currentPageId],
                })
              }}
              isUpdatingPageReadStatus={updatePageReadStatusMutation.isPending}
            />
          </>
        )
      }}
    </QueryResult>
  )
}

function deriveNextpageProps(
  t: TFunction,
  info: PageNavigationInformation,
  chapterId: string | null,
  now: Date,
  organizationSlug: string,
  courseSlug: string,
  currentPageId: string,
): NextPageNavigationProps {
  const res: NextPageNavigationProps = {
    title: t("reached-end-of-topic"),
    subtitle: t("proceed-to-next-topic"),
    nextTitle: "",
    chapterFrontPageURL: coursePageRoute(
      organizationSlug,
      courseSlug,
      info.chapter_front_page?.url_path ?? "",
    ),
    currentPageRead: info.current_page_read,
  }

  const endOfCourse = info.next_page === null || info.next_page === undefined
  const endOfChapter = info.next_page?.chapter_id !== chapterId
  const currentPageIsChapterFrontPage = Boolean(
    info.chapter_front_page && info.chapter_front_page.chapter_front_page_id === currentPageId,
  )
  let nextPageIsNotOpen = false
  if (info.next_page?.chapter_opens_at !== null && info.next_page?.chapter_opens_at !== undefined) {
    const diffSeconds = differenceInSeconds(parseISO(info.next_page.chapter_opens_at), now)
    if (diffSeconds > 0) {
      nextPageIsNotOpen = true
    }
  }

  if (info.previous_page !== null && info.previous_page !== undefined) {
    res.previous = coursePageRoute(organizationSlug, courseSlug, info.previous_page.url_path)
    res.previousTitle = info.previous_page.title
  }
  if (info.next_page !== null && info.next_page !== undefined) {
    res.nextTitle = info.next_page.title
    res.url = coursePageRoute(organizationSlug, courseSlug, info.next_page.url_path)
  }

  if (currentPageIsChapterFrontPage) {
    res.title = t("start-studying")
    res.subtitle = t("proceed-to-the-first-topic")
    delete res.chapterFrontPageURL
  }

  if (endOfChapter) {
    res.title = t("impressive-reached-end-of-chapter")
    res.subtitle = t("proceed-to-the-next-chapter")
  }

  if (endOfCourse) {
    res.title = t("title-congratulations")
    res.subtitle = t("reached-end-of-course-material")
    res.nextTitle = t("action-back-to-front-page")
    res.url = courseFrontPageRoute(organizationSlug, courseSlug)
  }

  if (nextPageIsNotOpen) {
    res.nextTitle = t("closed")
    delete res.url
    if (
      info.next_page?.chapter_opens_at !== null &&
      info.next_page?.chapter_opens_at !== undefined
    ) {
      const diffSeconds = differenceInSeconds(parseISO(info.next_page.chapter_opens_at), now)
      if (diffSeconds <= 0) {
        res.nextTitle = t("opens-now")
      } else if (diffSeconds < 60 * 10) {
        const minutes = Math.floor(diffSeconds / 60)
        const seconds = diffSeconds % 60
        const formatted = formatDuration({
          minutes,
          seconds,
        })
        res.nextTitle = t("opens-in-time", { "relative-time": formatted })
      } else {
        res.nextTitle = t("available-at-timestamp", {
          timestamp: dateToString(info.next_page.chapter_opens_at),
        })
      }
    }
  }

  return res
}

export default NextPage
