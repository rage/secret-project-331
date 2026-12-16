"use client"

import { css, cx } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { useEffect, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import type { CourseManagementPagesProps } from "@/app/(layout)/manage/courses/[id]/types"
import { headingCss } from "@/components/credit-registration/styles"
import {
  previewCompletionDeletionsForExerciseReset,
  resetExercisesForSelectedUsers,
} from "@/generated/api/sdk.generated"
import type { ResetExercisesPayload, UserDetail } from "@/generated/api/types.generated"
import { useUsers } from "@/hooks/useUsers"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { baseTheme, fontWeights } from "@/shared-module/common/styles"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { Button, Dialog, QueryResult } from "@/shared-module/components"

import CompletionDeletionWarnings from "./CompletionDeletionWarnings"
import ExerciseList from "./ExerciseList"
import ResetFilter from "./ResetFilter"
import SelectedUsers from "./SelectedUsers"

export interface ResetFormFields {
  deleteCompletions: boolean
  onlyResetBelowThreshold: boolean
  pointsThreshold: number | null
  resetAllBelowMaxPoints: boolean
  resetOnlyLockedPeerReviews: boolean
  selectedExercises: Record<string, boolean>
}

const ResetExercises: React.FC<CourseManagementPagesProps> = ({ courseId }) => {
  const { t } = useTranslation()
  const { data: users, isLoading } = useUsers(courseId)
  const [selectedUsers, setSelectedUsers] = useState<UserDetail[]>([])
  const [isModalOpen, setIsModalOpen] = useState(false)
  // Keys the completion deletion preview, so each opening of the dialog waits for a fresh one.
  const [dialogOpening, setDialogOpening] = useState(0)

  const { control, watch, setValue } = useForm<ResetFormFields>({
    defaultValues: {
      deleteCompletions: false,
      onlyResetBelowThreshold: false,
      pointsThreshold: null,
      resetAllBelowMaxPoints: false,
      resetOnlyLockedPeerReviews: false,
      selectedExercises: {},
    },
  })
  const deleteCompletions = watch("deleteCompletions")
  const resetOnlyLockedPeerReviews = watch("resetOnlyLockedPeerReviews")
  const resetAllBelowMaxPoints = watch("resetAllBelowMaxPoints")
  const threshold = watch("pointsThreshold")
  const selectedExercisesMap = watch("selectedExercises")
  // Not memoized: react-hook-form mutates the object `watch` returns in place, so a memo keyed on
  // it would never see a new reference and would hold the empty first-render result, leaving the
  // reset button disabled however many exercises the user ticks.
  const selectedExerciseIds = Object.entries(selectedExercisesMap)
    .filter(([, selected]) => selected)
    .map(([id]) => id)
  const setSelectedExerciseIds = (ids: string[]) => {
    setValue("selectedExercises", Object.fromEntries(ids.map((id) => [id, true])))
  }

  useEffect(() => {
    if (!users) {
      return
    }
    const urlParams = new URLSearchParams(window.location.search)
    const userIdFromUrl = urlParams.get("user_id")

    if (userIdFromUrl) {
      const user = users.find((u) => u.user_id === userIdFromUrl)
      if (user) {
        addUser(user)
      }
    }
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [users])

  const addUser = (user: UserDetail) => {
    if (!selectedUsers.some((u) => u.user_id === user.user_id)) {
      setSelectedUsers([...selectedUsers, user])
    }
  }

  const removeUser = (userId: string) => {
    setSelectedUsers(selectedUsers.filter((user) => user.user_id !== userId))
  }

  const payload: ResetExercisesPayload = {
    user_ids: selectedUsers.map((u) => u.user_id),
    exercise_ids: selectedExerciseIds,
    threshold,
    reset_all_below_max_points: resetAllBelowMaxPoints,
    reset_only_locked_peer_reviews: resetOnlyLockedPeerReviews,
    delete_completions: deleteCompletions,
  }
  const nothingToReset = selectedUsers.length === 0 || selectedExerciseIds.length === 0

  const completionDeletionsQuery = useQuery({
    // oxlint-disable-next-line i18next/no-literal-string
    queryKey: ["previewCompletionDeletionsForExerciseReset", courseId, payload, dialogOpening],
    queryFn: () =>
      previewCompletionDeletionsForExerciseReset({
        body: payload,
        path: { course_id: courseId },
        throwOnError: true,
      }),
    enabled: isModalOpen && deleteCompletions && !nothingToReset,
    gcTime: 0,
  })

  const resetMutation = useToastMutation(
    () =>
      resetExercisesForSelectedUsers({
        body: payload,
        path: {
          course_id: courseId,
        },
      }),
    {
      notify: true,
      method: "POST",
    },
    {
      onSuccess: () => {
        setSelectedUsers([])
        setSelectedExerciseIds([])
        setValue("deleteCompletions", false)
        setIsModalOpen(false)
      },
    },
  )

  return (
    <div>
      <h1
        className={cx(
          headingCss,
          css`
            padding-bottom: var(--space-4);
          `,
        )}
      >
        {t("title-reset-exercises")}
      </h1>
      <div
        className={css`
          display: flex;
          flex-direction: column;
          justify-content: center;
        `}
      >
        <SelectedUsers
          selectedUsers={selectedUsers}
          removeUser={removeUser}
          isLoading={isLoading}
          addUser={addUser}
          {...omitUndefined({ users })}
        />
      </div>

      <ResetFilter control={control} />

      <div
        className={css`
          border: 1px solid #e4e4e4;
          margin-bottom: 30px;
        `}
      ></div>

      <ExerciseList
        courseId={courseId}
        control={control}
        selectedExerciseIds={selectedExerciseIds}
        setSelectedExerciseIds={setSelectedExerciseIds}
      />

      <div>
        <Button
          onClick={() => {
            setDialogOpening((n) => n + 1)
            setIsModalOpen(true)
          }}
          variant="primary"
          size={"medium"}
          className={css`
            margin-top: 1rem;
          `}
        >
          {t("button-text-submit-and-reset")}
        </Button>
      </div>

      {isModalOpen && (
        <Dialog
          onClose={() => setIsModalOpen(false)}
          title={t("confirm-reset-title")}
          open={isModalOpen}
          actions={[
            {
              variant: "primary",
              onClick: () => resetMutation.mutate(),
              disabled:
                nothingToReset || (deleteCompletions && !completionDeletionsQuery.isSuccess),
              label: t("button-reset"),
            },
            {
              variant: "secondary",
              onClick: () => setIsModalOpen(false),
              label: t("button-text-cancel"),
            },
          ]}
        >
          <div
            className={css`
              padding-left: -10px;
            `}
          >
            <p
              className={css`
                font-weight: ${fontWeights.medium};
                font-size: ${baseTheme.fontSizes[2]}px;
                padding-left: -10px;
              `}
            >
              {t("confirm-reset-message")}
            </p>
            {(resetAllBelowMaxPoints || threshold || resetOnlyLockedPeerReviews) && (
              <div>
                <p
                  className={css`
                    margin-top: 1rem;
                    opacity: 0.8;
                    color: #1a2333;
                  `}
                >
                  {t("filters")}:
                </p>
                {resetAllBelowMaxPoints && <p>{t("label-reset-only-if-less-than-max-points")}</p>}
                {threshold && (
                  <p>{t("label-reset-only-if-less-than-threshold", { threshold: threshold })}</p>
                )}
                {resetOnlyLockedPeerReviews && <p>{t("label-reset-only-if-reviewedAndLocked")}</p>}
              </div>
            )}
            {deleteCompletions && !nothingToReset && (
              <div
                className={css`
                  margin-top: 1rem;
                `}
              >
                <QueryResult query={completionDeletionsQuery} treatEmptyAsData>
                  {(deletedCompletions) => (
                    <CompletionDeletionWarnings
                      deletedCompletions={deletedCompletions}
                      users={selectedUsers}
                    />
                  )}
                </QueryResult>
              </div>
            )}
          </div>
        </Dialog>
      )}
    </div>
  )
}

export default ResetExercises
