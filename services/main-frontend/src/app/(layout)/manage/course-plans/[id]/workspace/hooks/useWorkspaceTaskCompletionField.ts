import { useEffect } from "react"
import { useForm } from "react-hook-form"

/**
 * Form state for a task's completion checkbox: follows the server value, saves the member's
 * toggles with `onToggle`. A failed save is reverted through `isCompleted`; resetting the field here
 * would fire the watcher again and save the old value.
 */
export function useWorkspaceTaskCompletionField(
  isCompleted: boolean,
  onToggle: (isCompleted: boolean) => Promise<void>,
) {
  const { control, setValue, watch } = useForm<{ isCompleted: boolean }>({
    defaultValues: { isCompleted },
  })

  useEffect(() => {
    setValue("isCompleted", isCompleted)
  }, [isCompleted, setValue])

  useEffect(() => {
    const subscription = watch((values, meta) => {
      if (meta.name !== "isCompleted" || values.isCompleted === isCompleted) {
        return
      }
      onToggle(Boolean(values.isCompleted)).catch(() => undefined)
    })
    return () => subscription.unsubscribe()
  }, [isCompleted, onToggle, watch])

  return { control }
}
