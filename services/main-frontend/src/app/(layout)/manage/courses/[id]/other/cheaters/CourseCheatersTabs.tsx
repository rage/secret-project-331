"use client"

import { css } from "@emotion/css"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"
import { Label } from "react-aria-components"
import { useTranslation } from "react-i18next"

import EndQuestionAnswerCard from "@/app/(layout)/manage/course-instances/[id]/points/user_id/EndQuestionAnswerCard"
import { UserDisplay } from "@/components/UserDisplay"
import {
  getCourseFlaggedSuspectedCheatersCountQueryKey,
  getCourseSuspectedCheatersOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import {
  confirmCourseSuspectedCheater,
  dismissCourseSuspectedCheater,
} from "@/generated/api/sdk.generated"
import type { SuspectedCheaterStatus } from "@/generated/api/types.generated"
import { useCourseEndQuestionsWithAnswersForCheaters } from "@/hooks/useCourseEndQuestionsWithAnswersForCheaters"
import { useCourseStructure } from "@/hooks/useCourseStructure"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { baseTheme, typography } from "@/shared-module/common/styles"
import {
  Button,
  QueryResult,
  Table,
  useDialog,
  useFocusAfterRemoval,
} from "@/shared-module/components"

const COLUMN_ID = {
  STUDENT_ID: "studentId",
  POINTS: "points",
  DURATION: "duration",
  ACTIONS: "actions",
} as const

interface CourseCheatersProps {
  courseId: string
  status: SuspectedCheaterStatus
}

const CourseCheaterTabs: React.FC<React.PropsWithChildren<CourseCheatersProps>> = ({
  courseId,
  status,
}) => {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const { confirm } = useDialog()
  const endAnswersQuery = useCourseEndQuestionsWithAnswersForCheaters(courseId)
  const courseStructureQuery = useCourseStructure(courseId)

  // Each tab can move a student to the other states. Confirm is offered on the flagged and
  // dismissed tabs; dismiss on the flagged and confirmed tabs. (On the flagged tab both apply.)
  const canConfirm = status === "Flagged" || status === "Dismissed"
  const canDismiss = status === "Flagged" || status === "ConfirmedCheating"
  const showActions = canConfirm || canDismiss

  const listTitle =
    status === "ConfirmedCheating"
      ? t("confirmed-cheaters-list")
      : status === "Dismissed"
        ? t("dismissed-cheaters-list")
        : t("cheaters-list")

  const suspectedCheaters = useQuery({
    ...getCourseSuspectedCheatersOptions({
      path: {
        course_id: courseId,
      },
      query: {
        status,
      },
    }),
  })

  // Confirm and dismiss move the student to a different status. Refetch this list (the student
  // leaves it) and invalidate the flagged-count badge (course tabs) and overview review banner,
  // which are owned by other components. The destination tab is a separate route that refetches on
  // navigation, so it does not need explicit invalidation here.
  const { containerRef, listHeadingRef, remember } = useFocusAfterRemoval(suspectedCheaters.data)
  const handleActionSuccess = () => {
    // The acted-on row is gone after the refetch; focus moves to the list heading.
    remember()
    suspectedCheaters.refetch()
    queryClient.invalidateQueries({
      queryKey: getCourseFlaggedSuspectedCheatersCountQueryKey({
        path: { course_id: courseId },
      }),
    })
  }

  const handleConfirm = useToastMutation(
    (id: string) => {
      if (!id) {
        throw new Error("Student ID undefined")
      }

      return confirmCourseSuspectedCheater({
        path: {
          course_id: courseId,
          user_id: id,
        },
      })
    },
    {
      notify: true,
      successMessage: t("cheating-confirmed-successfully"),
      method: "POST",
    },
    { onSuccess: handleActionSuccess },
  )

  const handleDismiss = useToastMutation(
    (id: string) => {
      if (!id) {
        throw new Error("Student ID undefined")
      }

      return dismissCourseSuspectedCheater({
        path: {
          course_id: courseId,
          user_id: id,
        },
      })
    },
    {
      notify: true,
      successMessage: t("suspicion-dismissed-successfully"),
      method: "POST",
    },
    { onSuccess: handleActionSuccess },
  )

  // Confirming fails the student, so always ask first.
  const onConfirmClick = async (userId: string) => {
    const confirmed = await confirm({
      message: t("confirm-cheating-dialog-message"),
      title: t("confirm-cheating-dialog-title"),
    })
    if (confirmed) {
      handleConfirm.mutate(userId)
    }
  }

  // Dismissing from the confirmed tab un-fails the student and restores their grade; dismissing a
  // flagged student drops the suspicion. Both ask first.
  const onDismissClick = async (userId: string) => {
    const confirmed = await confirm({
      message:
        status === "ConfirmedCheating"
          ? t("dismiss-from-confirmed-dialog-message")
          : t("dismiss-flagged-dialog-message"),
      title: t("dismiss-suspicion"),
    })
    if (confirmed) {
      handleDismiss.mutate(userId)
    }
  }

  return (
    <div ref={containerRef}>
      <h2
        ref={listHeadingRef}
        tabIndex={-1}
        className={css`
          font-size: ${typography.h6};
          font-weight: 500;
          margin-bottom: 0.8rem;
        `}
      >
        {listTitle}
      </h2>
      <QueryResult
        query={suspectedCheaters}
        emptyFallback={
          <div
            className={css`
              background: #e4e5e6;
              padding: 1.25rem;
              text-align: center;
              display: flex;
              justify-content: center;
              align-items: center;
              border-radius: 6px;
              color: ${baseTheme.colors.gray[700]};

              span {
                margin-left: 0.4rem;
              }
            `}
          >
            <div>
              <ExclamationTriangle size={16} weight="bold" aria-hidden="true" />
              <span>{t("list-cheaters-of-cheaters-empty-state")}</span>
            </div>
          </div>
        }
      >
        {(data) => (
          <Table
            caption={listTitle}
            showCaption
            expandableRow={(row) => {
              const userAnswers = endAnswersQuery.data
                ?.filter(
                  (x) => x.user_id === row.user_id && x.course_module_id === row.course_module_id,
                )
                .toSorted((x) => x.question_serial_number)
              const moduleName =
                courseStructureQuery.data?.modules.find((x) => x.id === row.course_module_id)
                  ?.name ?? t("unknown-course")
              if (!userAnswers) {
                return null
              }
              return (
                <>
                  <Label>{t("module-end-question-answers", { moduleName })}</Label>
                  <EndQuestionAnswerCard endAnswers={userAnswers} />
                </>
              )
            }}
            rows={data}
            rowKey={(row) => row.user_id}
            columns={[
              {
                header: t("label-student"),
                cell: ({
                  row: {
                    original: { user_id },
                  },
                }) => <UserDisplay userId={user_id} courseId={courseId} />,
              },
              {
                id: COLUMN_ID.POINTS,
                header: t("points"),
                cell: ({ row }) => row.original.total_points,
              },
              {
                id: COLUMN_ID.DURATION,
                header: t("duration"),
                cell: ({
                  row: {
                    original: { total_duration_seconds },
                  },
                }) => {
                  const durationHours = total_duration_seconds
                    ? Math.round((total_duration_seconds / 3600) * 10) / 10
                    : 0
                  const durationText = total_duration_seconds
                    ? `${durationHours} ${t("hours")} (${total_duration_seconds} ${t("seconds")})`
                    : `0 ${t("hours")}`
                  return (
                    <span aria-label={`${t("duration")}: ${durationText}`}>
                      {total_duration_seconds
                        ? `${durationHours}${t("hours-short")}`
                        : `0${t("hours-short")}`}
                    </span>
                  )
                },
              },
              ...(showActions
                ? [
                    {
                      id: COLUMN_ID.ACTIONS,
                      header: t("actions"),
                      cell: ({
                        row: {
                          original: { user_id },
                        },
                      }: {
                        row: { original: { user_id: string } }
                      }) => (
                        <>
                          {canConfirm && (
                            <Button
                              className="threshold-btn"
                              variant="primary"
                              size="medium"
                              onClick={() => onConfirmClick(user_id)}
                              aria-label={t("confirm-cheating-for-student", {
                                action: t("confirm-cheating"),
                                label: t("student-id"),
                                id: user_id,
                              })}
                            >
                              {t("confirm-cheating")}
                            </Button>
                          )}
                          {canDismiss && (
                            <Button
                              className="threshold-btn"
                              variant="secondary"
                              size="medium"
                              onClick={() => onDismissClick(user_id)}
                              aria-label={t("confirm-cheating-for-student", {
                                action: t("dismiss-suspicion"),
                                label: t("student-id"),
                                id: user_id,
                              })}
                            >
                              {t("dismiss-suspicion")}
                            </Button>
                          )}
                        </>
                      ),
                    },
                  ]
                : []),
            ]}
          />
        )}
      </QueryResult>
    </div>
  )
}

export default CourseCheaterTabs
