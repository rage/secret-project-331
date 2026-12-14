"use client"

import { css, cx } from "@emotion/css"
import { Pencil, Trash } from "@vectopus/atlas-icons-react"
import { useEffect, useRef, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import type {
  CourseDesignerCourseStatus,
  CourseDesignerPlanStageTask,
  PlanMemberWithDetails,
} from "@/generated/api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import {
  Badge,
  Button,
  Checkbox,
  itemHeadingProps,
  Link,
  Select,
  TextArea,
  TextField,
  TONE,
  useDialog,
} from "@/shared-module/components"

import { formatPlanMemberName } from "../../../coursePlanMembers"
import { useWorkspaceTaskCompletionField } from "../hooks/useWorkspaceTaskCompletionField"
import { automaticTaskLink, automaticTaskReason } from "./automaticTasks"

const taskRowStyles = css`
  display: flex;
  align-items: flex-start;
  gap: 0.5rem;
  padding: 0.5rem 0;
  border-bottom: 1px solid ${baseTheme.colors.gray[100]};
  min-width: 0;

  :last-child {
    border-bottom: none;
  }
`

const taskRowCheckboxWrapperStyles = css`
  margin-bottom: 0;
  flex: 0 0 auto;
  width: auto;
  min-width: auto;
  display: flex;
  align-items: center;

  input[type="checkbox"] {
    transform: none;
  }
`

/** Lighter icons at rest; gray-400 still meets the 3:1 non-text contrast minimum on white. */
const taskRowActionsStyles = css`
  display: flex;
  gap: 0.25rem;
  flex-shrink: 0;
  --btn-icon-fg: ${baseTheme.colors.gray[400]};

  @media (hover: none) {
    --btn-icon-fg: ${baseTheme.colors.gray[700]};
  }
`

const taskRowWithHoverStyles = css`
  :hover .task-row-actions,
  :focus-within .task-row-actions {
    --btn-icon-fg: ${baseTheme.colors.gray[700]};
  }
`

const taskActionButtonStyles = css`
  padding: 0.35rem;
  min-width: 0;
`

const taskDeleteButtonStyles = css`
  --btn-icon-fg-hover: ${baseTheme.colors.crimson[600]};
`

const taskContentStyles = css`
  flex: 1 1 0%;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
`

const taskTitleStyles = css`
  display: block;
  min-height: 1.25rem;
  font-size: 0.95rem;
  line-height: 1.25;
  color: ${baseTheme.colors.gray[800]};
  overflow-wrap: break-word;
`

const taskTitleCompletedStyles = css`
  text-decoration: line-through;
  color: ${baseTheme.colors.gray[500]};
`

const taskDescriptionStyles = css`
  margin: 0;
  font-size: 0.85rem;
  line-height: 1.4;
  color: ${baseTheme.colors.gray[600]};
  white-space: pre-wrap;
  overflow-wrap: break-word;
`

const automaticReasonStyles = css`
  margin: 0;
  font-size: 0.85rem;
  line-height: 1.4;
  color: ${baseTheme.colors.gray[600]};
`

const automaticReasonLabelStyles = css`
  font-weight: 600;
  color: ${baseTheme.colors.gray[800]};
`

const automaticStatusStyles = css`
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  margin-top: 1px;
  border-radius: 999px;
`

const automaticStatusOpenStyles = css`
  border: 2px dotted ${baseTheme.colors.gray[500]};
`

const automaticStatusDoneStyles = css`
  background: ${baseTheme.colors.green[600]};
  color: ${baseTheme.colors.clear[50]};
`

const automaticTaskLinkStyles = css`
  flex-shrink: 0;
`

const taskMetaStyles = css`
  display: flex;
  flex-wrap: wrap;
  gap: 0.35rem;
`

const editFormStyles = css`
  flex: 1 1 0%;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 0.25rem 0 0.5rem;
`

const editActionsStyles = css`
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
`

const UNASSIGNED = ""

export const taskHeadingId = (taskId: string) => `task-${taskId}-heading`
const TITLE_FIELD = "title" as const

interface TaskEditFormValues {
  title: string
  description: string
  assigneeUserId: string
}

/** Fields of a task edit that changed; absent fields stay as they are. */
export interface TaskChanges {
  title?: string
  /** An empty string clears the description. */
  description?: string
  /** `null` unassigns the task. */
  assigneeUserId?: string | null
}

interface WorkspaceTaskRowProps {
  task: CourseDesignerPlanStageTask
  members: PlanMemberWithDetails[]
  /** The plan's course, for automatic tasks; `null` before it is created. */
  courseStatus: CourseDesignerCourseStatus | null
  /** Saves the task's completion; rejects when the save fails. */
  onToggle: (isCompleted: boolean) => Promise<void>
  onDelete: () => void
  /** Saves an edit; rejects when the save fails so the editor stays open. */
  onSave: (changes: TaskChanges) => Promise<void>
  /** The task's completion is being saved. */
  isUpdating: boolean
  isDeleting: boolean
  /** Hides editing and deleting, and disables the completion checkbox. */
  isReadOnly: boolean
}

/** Round done/not done marker for an automatic task, which cannot be ticked by hand. */
function AutomaticTaskStatus({ isCompleted }: { isCompleted: boolean }) {
  const { t } = useTranslation()
  return (
    <span
      role="img"
      aria-label={t(
        isCompleted
          ? "course-plans-task-automatic-status-done"
          : "course-plans-task-automatic-status-open",
      )}
      className={cx(
        automaticStatusStyles,
        isCompleted ? automaticStatusDoneStyles : automaticStatusOpenStyles,
      )}
    >
      {isCompleted && (
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2 6.3l2.6 2.6L10 3.4" fill="none" stroke="currentColor" strokeWidth="2" />
        </svg>
      )}
    </span>
  )
}

/** One task with its completion control, details, and an inline editor. */
export default function WorkspaceTaskRow({
  task,
  members,
  courseStatus,
  onToggle,
  onDelete,
  onSave,
  isUpdating,
  isDeleting,
  isReadOnly,
}: WorkspaceTaskRowProps) {
  const { t } = useTranslation()
  const { confirm } = useDialog()
  const { control: completionControl } = useWorkspaceTaskCompletionField(
    task.is_completed,
    onToggle,
  )
  const isAutomatic = Boolean(task.automatic_check)
  const [isEditing, setIsEditing] = useState(false)
  const [isSaving, setIsSaving] = useState(false)
  const editButtonRef = useRef<HTMLButtonElement>(null)
  const editFormRef = useRef<HTMLFormElement>(null)
  const shouldRestoreFocusRef = useRef(false)

  const { control, handleSubmit, reset, setFocus, watch } = useForm<TaskEditFormValues>({
    defaultValues: toFormValues(task),
  })
  const title = watch("title") ?? ""

  useEffect(() => {
    if (isEditing) {
      setFocus(TITLE_FIELD)
    } else if (shouldRestoreFocusRef.current) {
      shouldRestoreFocusRef.current = false
      editButtonRef.current?.focus()
    }
  }, [isEditing, setFocus])

  useEffect(() => {
    const form = editFormRef.current
    if (!isEditing || form === null) {
      return
    }
    const cancelOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        event.stopPropagation()
        shouldRestoreFocusRef.current = true
        setIsEditing(false)
      }
    }
    form.addEventListener("keydown", cancelOnEscape)
    return () => form.removeEventListener("keydown", cancelOnEscape)
  }, [isEditing])

  const assignee = members.find((member) => member.user_id === task.assignee_user_id) ?? null

  const assigneeOptions = [
    { value: UNASSIGNED, label: t("course-plans-task-unassigned") },
    ...members.map((member) => ({
      value: member.user_id,
      label: formatPlanMemberName(member),
    })),
  ]

  const startEditing = () => {
    reset(toFormValues(task))
    setIsEditing(true)
  }

  const stopEditing = () => {
    shouldRestoreFocusRef.current = true
    setIsEditing(false)
  }

  const confirmDelete = async () => {
    const isConfirmed = await confirm({
      title: t("course-plans-task-delete-confirm-title"),
      message: t(
        task.is_auto_generated
          ? "course-plans-task-delete-confirm-default"
          : "course-plans-task-delete-confirm",
        { task: task.title },
      ),
      confirmLabel: t("button-text-delete"),
      isDestructive: true,
    })
    if (isConfirmed) {
      onDelete()
    }
  }

  const submitEdit = handleSubmit(async (values) => {
    const changes: TaskChanges = {}
    const nextTitle = values.title.trim()
    const nextDescription = values.description.trim()
    const nextAssignee = values.assigneeUserId === UNASSIGNED ? null : values.assigneeUserId
    if (nextTitle !== task.title) {
      changes.title = nextTitle
    }
    if (nextDescription !== (task.description ?? "")) {
      changes.description = nextDescription
    }
    if (nextAssignee !== (task.assignee_user_id ?? null)) {
      changes.assigneeUserId = nextAssignee
    }
    if (Object.keys(changes).length === 0) {
      stopEditing()
      return
    }
    setIsSaving(true)
    try {
      await onSave(changes)
      stopEditing()
    } catch {
      // The failed request already showed an error toast; keep the editor open for a retry.
    } finally {
      setIsSaving(false)
    }
  })

  if (isEditing) {
    return (
      <li className={taskRowStyles}>
        <form
          className={editFormStyles}
          aria-label={t("course-plans-task-edit-form-label", { task: task.title })}
          ref={editFormRef}
          onSubmit={(event) => void submitEdit(event)}
        >
          <TextField
            id={`task-${task.id}-title`}
            name="title"
            control={control}
            label={t("course-plans-task-title-label")}
            isRequired
            maxLength={255}
            isDisabled={isSaving}
          />
          <TextArea
            id={`task-${task.id}-description`}
            name="description"
            control={control}
            label={t("course-plans-task-description-label")}
            description={t("course-plans-task-description-hint")}
            rows={3}
            autoResize
            isDisabled={isSaving}
          />
          <Select
            id={`task-${task.id}-assignee`}
            name="assigneeUserId"
            control={control}
            label={t("course-plans-task-assignee-label")}
            options={assigneeOptions}
            isDisabled={isSaving}
          />
          <div className={editActionsStyles}>
            <Button variant="secondary" size="small" onClick={stopEditing} disabled={isSaving}>
              {t("button-text-cancel")}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="small"
              disabled={isSaving || title.trim().length === 0}
              isLoading={isSaving}
            >
              {t("button-text-save")}
            </Button>
          </div>
        </form>
      </li>
    )
  }

  const automaticLink =
    task.automatic_check && courseStatus && !task.is_completed
      ? automaticTaskLink(task.automatic_check, courseStatus.course_id, t)
      : null

  return (
    <li className={cx(taskRowStyles, taskRowWithHoverStyles)}>
      {isAutomatic ? (
        <AutomaticTaskStatus isCompleted={task.is_completed} />
      ) : (
        <Checkbox
          name="isCompleted"
          control={completionControl}
          label=""
          aria-label={task.title}
          isDisabled={isUpdating || isReadOnly}
          className={taskRowCheckboxWrapperStyles}
        />
      )}
      <div className={taskContentStyles}>
        <span
          id={taskHeadingId(task.id)}
          {...itemHeadingProps}
          className={cx(taskTitleStyles, task.is_completed && taskTitleCompletedStyles)}
        >
          {task.title}
        </span>
        {task.description && <p className={taskDescriptionStyles}>{task.description}</p>}
        {task.automatic_check && (
          <p className={automaticReasonStyles}>
            <span className={automaticReasonLabelStyles}>
              {t("course-plans-task-automatic-reason-label")}
            </span>{" "}
            {automaticTaskReason(task.automatic_check, task.is_completed, courseStatus, t)}
          </p>
        )}
        {(assignee !== null || task.is_auto_generated) && (
          <div className={taskMetaStyles}>
            {assignee !== null && (
              <Badge tone={TONE.INFO} size="compact">
                {t("course-plans-task-assigned-to", { name: formatPlanMemberName(assignee) })}
              </Badge>
            )}
            {task.is_auto_generated && (
              <Badge tone={TONE.NEUTRAL} size="compact">
                {t("course-plans-task-default")}
              </Badge>
            )}
          </div>
        )}
      </div>
      {automaticLink && (
        <Link
          href={automaticLink.href}
          styledAsButton
          variant="secondary"
          size="small"
          className={automaticTaskLinkStyles}
        >
          {automaticLink.label}
        </Link>
      )}
      {isReadOnly ? null : (
        <div className={cx(taskRowActionsStyles, "task-row-actions")}>
          <Button
            ref={editButtonRef}
            variant="icon"
            size="small"
            onClick={startEditing}
            aria-label={t("course-plans-task-edit", { task: task.title })}
            className={taskActionButtonStyles}
          >
            <Pencil size={16} />
          </Button>
          <Button
            variant="icon"
            size="small"
            onClick={() => void confirmDelete()}
            disabled={isDeleting}
            aria-label={t("course-plans-task-delete", { task: task.title })}
            className={cx(taskActionButtonStyles, taskDeleteButtonStyles)}
          >
            <Trash size={16} />
          </Button>
        </div>
      )}
    </li>
  )
}

function toFormValues(task: CourseDesignerPlanStageTask): TaskEditFormValues {
  return {
    title: task.title,
    description: task.description ?? "",
    assigneeUserId: task.assignee_user_id ?? UNASSIGNED,
  }
}
