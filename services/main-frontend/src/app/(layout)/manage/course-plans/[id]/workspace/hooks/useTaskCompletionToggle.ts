import { useQueryClient } from "@tanstack/react-query"
import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import {
  getCourseDesignerPlanQueryKey,
  updateCourseDesignerStageTaskMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { CourseDesignerPlanDetails } from "@/generated/api/types.generated"
import {
  errorNotificationMessage,
  showErrorNotification,
} from "@/shared-module/common/components/Notifications/notificationHelpers"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"

interface TaskCompletionToggleCallbacks {
  /** Runs once no toggle is saving, to refetch the plan. */
  onSettled: () => void
  /** Runs before a failed toggle is put back, with the completion the task returns to. */
  onRevert: (taskId: string, isCompleted: boolean) => void
}

/**
 * Marks plan tasks done or not done, showing the change at once and reverting it with an error
 * toast when the save fails. Render tasks through `withPendingCompletions` so a plan refetch that
 * lands mid-save cannot show the old state.
 */
export function useTaskCompletionToggle(
  planId: string,
  { onSettled, onRevert }: TaskCompletionToggleCallbacks,
) {
  const { t } = useTranslation("errors")
  const queryClient = useQueryClient()
  const planQueryKey = getCourseDesignerPlanQueryKey({ path: { plan_id: planId } })
  const [pendingCompletions, setPendingCompletions] = useState<ReadonlyMap<string, boolean>>(
    new Map(),
  )
  // A refetch while another toggle is saving would return that task's old state and undo it.
  const pendingSaveCountRef = useRef(0)

  const setCachedCompletion = (taskId: string, isCompleted: boolean) => {
    queryClient.setQueryData<CourseDesignerPlanDetails>(planQueryKey, (details) =>
      details === undefined
        ? details
        : {
            ...details,
            stages: details.stages.map((stage) => ({
              ...stage,
              tasks: stage.tasks.map((task) =>
                task.id === taskId ? { ...task, is_completed: isCompleted } : task,
              ),
            })),
          },
    )
  }

  // Error toast only: a toast for every checkbox click would be noise.
  const mutation = useToastMutationOptions(
    updateCourseDesignerStageTaskMutation(),
    { notify: false },
    {
      onMutate: async ({ path, body }) => {
        pendingSaveCountRef.current += 1
        setPendingCompletions((pending) =>
          new Map(pending).set(path.task_id, Boolean(body.is_completed)),
        )
        await queryClient.cancelQueries({ queryKey: planQueryKey })
        setCachedCompletion(path.task_id, Boolean(body.is_completed))
      },
      onSuccess: async (_data, { path, body }) => {
        // A refetch started before the save finished would still bring back the old state.
        await queryClient.cancelQueries({ queryKey: planQueryKey })
        setCachedCompletion(path.task_id, Boolean(body.is_completed))
      },
      // Reverts only this task: a snapshot of the whole plan would also undo other tasks' toggles.
      onError: (error, { path, body }) => {
        onRevert(path.task_id, !body.is_completed)
        setCachedCompletion(path.task_id, !body.is_completed)
        showErrorNotification({ message: errorNotificationMessage(error, t) })
      },
      onSettled: (_data, _error, { path }) => {
        setPendingCompletions((pending) => {
          const remaining = new Map(pending)
          remaining.delete(path.task_id)
          return remaining
        })
        pendingSaveCountRef.current -= 1
        if (pendingSaveCountRef.current === 0) {
          onSettled()
        }
      },
    },
  )

  /** Saves a task's completion; rejects when the save fails. */
  const toggleTask = async (taskId: string, isCompleted: boolean): Promise<void> => {
    await mutation.mutateAsync({
      body: { is_completed: isCompleted },
      path: { plan_id: planId, task_id: taskId },
    })
  }

  /** `tasks` with the completion of each task still saving as the user set it. */
  const withPendingCompletions = <Task extends { id: string; is_completed: boolean }>(
    tasks: Task[],
  ): Task[] =>
    tasks.map((task) => {
      const isCompleted = pendingCompletions.get(task.id)
      return isCompleted === undefined ? task : { ...task, is_completed: isCompleted }
    })

  return {
    toggleTask,
    withPendingCompletions,
    isSaving: (taskId: string) => pendingCompletions.has(taskId),
  }
}
