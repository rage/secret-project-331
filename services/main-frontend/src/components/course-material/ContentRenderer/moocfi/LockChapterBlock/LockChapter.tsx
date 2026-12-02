"use client"

import { css } from "@emotion/css"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { Padlock } from "@vectopus/atlas-icons-react"
import { useAtomValue, useSetAtom } from "jotai"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { describeLockRequirement } from "@/components/course-progress/chapterOpeningText"
import { getCourseMaterialChapterLockPreviewOptions } from "@/generated/course-material-api/@tanstack/react-query.generated"
import {
  getCourseMaterialChapterLockPreview,
  lockCourseMaterialChapter,
} from "@/generated/course-material-api/sdk.generated"
import { useChapterLockMessage } from "@/hooks/course-material/useChapterLockMessage"
import {
  refetchUserChapterLocks,
  useUserChapterLocks,
} from "@/hooks/course-material/useUserChapterLocks"
import { opensChaptersByPoints } from "@/hooks/course-material/useUserCourseProgress"
import { baseTheme, primaryFont } from "@/shared-module/common/styles"
import { LoadingRegion, useDialog, ErrorNotice } from "@/shared-module/components"
import { courseMaterialAtom } from "@/state/course-material"
import { refetchViewAtom } from "@/state/course-material/selectors"

import type { BlockRendererProps } from "../.."
import ChapterUnlockHint from "./ChapterUnlockHint"
import LockAnimation from "./LockAnimation"
import LockChapterLoadingView from "./LockChapterLoadingView"
import LockChapterLockedView from "./LockChapterLockedView"
import LockChapterUnlockedView from "./LockChapterUnlockedView"

interface LockChapterProps {
  chapterId: string
  blockProps: BlockRendererProps<unknown>
}

type LockState = "idle" | "locking" | "locked"

const LockChapter: React.FC<LockChapterProps> = ({ chapterId, blockProps }) => {
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const queryClient = useQueryClient()
  const triggerRefetch = useSetAtom(refetchViewAtom)
  const { confirm } = useDialog()
  const { t, i18n } = useTranslation()
  // oxlint-disable-next-line i18next/no-literal-string
  const [lockState, setLockState] = useState<LockState>("idle")
  const [showAnimation, setShowAnimation] = useState(false)
  const [isLoadingPreview, setIsLoadingPreview] = useState(false)
  const [previewError, setPreviewError] = useState<Error | null>(null)

  const courseId =
    courseMaterialState.status === "ready" ? (courseMaterialState.course?.id ?? null) : null
  const getUserLocks = useUserChapterLocks(courseId)

  const course = courseMaterialState.course
  const opensByPoints = opensChaptersByPoints(course)
  const lockMessage = useChapterLockMessage(chapterId)
  const getLockPreview = useQuery({
    ...getCourseMaterialChapterLockPreviewOptions({ path: { chapter_id: chapterId } }),
    enabled:
      course?.chapter_locking_enabled === true &&
      !opensByPoints &&
      getUserLocks.data?.find((status) => status.chapter_id === chapterId)?.status === "unlocked",
  })

  const lockMutation = useMutation({
    mutationFn: () =>
      lockCourseMaterialChapter({
        path: {
          chapter_id: chapterId,
        },
      }),
    onSuccess: async () => {
      // oxlint-disable-next-line i18next/no-literal-string
      setLockState("locking")
      setShowAnimation(true)
      await refetchUserChapterLocks(queryClient, courseId)
    },
  })

  if (!course?.chapter_locking_enabled) {
    return null
  }
  if (opensByPoints) {
    return <ChapterUnlockHint chapterId={chapterId} />
  }

  const handleLock = async () => {
    setPreviewError(null)
    setIsLoadingPreview(true)
    try {
      const preview = await getCourseMaterialChapterLockPreview({
        path: {
          chapter_id: chapterId,
        },
      })
      setIsLoadingPreview(false)

      let message: React.ReactNode = (
        <div
          className={css`
            font-family: ${primaryFont};
            line-height: 1.6;
          `}
        >
          <p
            className={css`
              margin: 0 0 1rem 0;
              color: ${baseTheme.colors.gray[700]};
            `}
          >
            {t("lock-chapter-confirm-message")}
          </p>
        </div>
      )

      if (preview.has_unreturned_exercises) {
        message = (
          <div
            className={css`
              font-family: ${primaryFont};
              line-height: 1.6;
            `}
          >
            <p
              className={css`
                margin: 0 0 1.5rem 0;
                color: ${baseTheme.colors.gray[700]};
              `}
            >
              {t("lock-chapter-confirm-message")}
            </p>
            <div
              className={css`
                padding: 1rem;
                background-color: ${baseTheme.colors.yellow[50]};
                border-left: 4px solid ${baseTheme.colors.yellow[500]};
                border-radius: 4px;
                margin-top: 1rem;
              `}
            >
              <p
                className={css`
                  margin: 0 0 0.5rem 0;
                  font-weight: 600;
                  color: ${baseTheme.colors.gray[900]};
                `}
              >
                {t("lock-chapter-unreturned-warning-title")}
              </p>
              <p
                className={css`
                  margin: 0 0 0.75rem 0;
                  color: ${baseTheme.colors.gray[700]};
                `}
              >
                {t("lock-chapter-unreturned-warning-message", {
                  count: preview.unreturned_exercises_count,
                })}
              </p>
              <ul
                className={css`
                  margin: 0;
                  padding-left: 1.5rem;
                  color: ${baseTheme.colors.gray[700]};
                `}
              >
                {preview.unreturned_exercises.map((exercise) => (
                  <li key={exercise.id}>{exercise.name}</li>
                ))}
              </ul>
            </div>
          </div>
        )
      }

      if (preview.pending_review_count > 0) {
        message = (
          <>
            {message}
            <p
              className={css`
                margin: 1rem 0 0 0;
                color: ${baseTheme.colors.gray[700]};
              `}
            >
              {t("chapter-pending-reviews", { count: preview.pending_review_count })}
            </p>
          </>
        )
      }

      const confirmed = await confirm({ message, title: t("lock-chapter-confirm-title") })
      if (confirmed) {
        lockMutation.mutate()
      }
    } catch (error) {
      setIsLoadingPreview(false)
      setPreviewError(
        error instanceof Error ? error : new Error(t("lock-chapter-preview-load-failed")),
      )
    }
  }

  const handleAnimationComplete = async () => {
    // oxlint-disable-next-line i18next/no-literal-string
    setLockState("locked")
    await triggerRefetch()
    await new Promise((resolve) => {
      setTimeout(resolve, 200)
    })
    setShowAnimation(false)
  }

  const currentChapterStatus = getUserLocks.data?.find((status) => status.chapter_id === chapterId)
  const currentChapterIsLocked = currentChapterStatus?.status === "completed_and_locked"
  const currentChapterIsNotAccessible =
    !currentChapterStatus || currentChapterStatus.status === "not_unlocked_yet"
  const isWaitingTeacherReviewForModelSolution =
    courseMaterialState.lockChapterContentState === "waiting_teacher_review"

  if (getUserLocks.isError) {
    return <ErrorNotice error={getUserLocks.error} />
  }

  if (getUserLocks.isLoading) {
    return <LoadingRegion />
  }

  const shouldShowLockedView = lockState === "locked" || currentChapterIsLocked

  return (
    <div
      className={css`
        margin: 2rem 0;
        position: relative;
      `}
    >
      {shouldShowLockedView ? (
        <LockChapterLockedView
          blockProps={blockProps}
          showTeacherReviewPendingMessage={isWaitingTeacherReviewForModelSolution}
        />
      ) : currentChapterIsNotAccessible ? (
        <div
          className={css`
            background: ${baseTheme.colors.clear[100]};
            border: 1px solid ${baseTheme.colors.gray[300]};
            border-radius: 8px;
            padding: 2.5rem 2rem;
            display: flex;
            flex-direction: column;
            align-items: center;
            gap: 1.5rem;
            text-align: center;
          `}
        >
          <div
            className={css`
              color: ${baseTheme.colors.gray[600]};
              display: flex;
              align-items: center;
              justify-content: center;
            `}
          >
            <Padlock size={48} />
          </div>
          <div
            className={css`
              display: flex;
              flex-direction: column;
              gap: 0.5rem;
              max-width: 500px;
            `}
          >
            <h3
              className={css`
                margin: 0;
                font-family: ${primaryFont};
                font-size: 1.25rem;
                font-weight: 600;
                color: ${baseTheme.colors.gray[700]};
              `}
            >
              {t("lock-chapter-title")}
            </h3>
            <p
              className={css`
                margin: 0;
                font-family: ${primaryFont};
                font-size: 0.9375rem;
                line-height: 1.6;
                color: ${baseTheme.colors.gray[600]};
              `}
            >
              {lockMessage?.text ?? t("chapter-locked-complete-previous")}
            </p>
          </div>
        </div>
      ) : lockState === "locking" ? (
        <LockChapterLoadingView />
      ) : (
        <LockChapterUnlockedView
          requirement={
            getLockPreview.data
              ? describeLockRequirement(getLockPreview.data, t, i18n.language)
              : null
          }
          pendingReviewCount={getLockPreview.data?.pending_review_count ?? 0}
          onLock={handleLock}
          isLocking={lockMutation.isPending}
          isLoadingPreview={isLoadingPreview}
          error={lockMutation.error as Error | null}
          previewError={previewError}
        />
      )}

      <div
        className={css`
          position: absolute;
          inset: 0;
          z-index: 10;
          display: ${showAnimation ? "grid" : "none"};
          place-items: center;
          background: rgba(255, 255, 255, 0.9);
          border-radius: 8px;
          pointer-events: ${showAnimation ? "auto" : "none"};
        `}
      >
        <LockAnimation onComplete={handleAnimationComplete} size={200} play={showAnimation} />
      </div>
    </div>
  )
}

export default LockChapter
