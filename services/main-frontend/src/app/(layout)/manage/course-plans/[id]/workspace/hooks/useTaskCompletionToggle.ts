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

/**
 * Marks plan tasks done or not done, showing the change in the plan at once and reverting it with
 * an error toast when the save fails.
 */
export function useTaskCompletionToggle(planId: string, onSettled: () => void) {
  const { t } = useTranslation("errors")
  const queryClient = useQueryClient()
  const planQueryKey = getCourseDesignerPlanQueryKey({ path: { plan_id: planId } })
  const [savingTaskIds, setSavingTaskIds] = useState<ReadonlySet<string>>(new Set())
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
        setSavingTaskIds((ids) => new Set(ids).add(path.task_id))
        await queryClient.cancelQueries({ queryKey: planQueryKey })
        setCachedCompletion(path.task_id, Boolean(body.is_completed))
      },
      // Reverts only this task: a snapshot of the whole plan would also undo other tasks' toggles.
      onError: (error, { path, body }) => {
        setCachedCompletion(path.task_id, !body.is_completed)
        showErrorNotification({ message: errorNotificationMessage(error, t) })
      },
      onSettled: (_data, _error, { path }) => {
        setSavingTaskIds((ids) => {
          const remaining = new Set(ids)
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

  return { toggleTask, savingTaskIds }
}
