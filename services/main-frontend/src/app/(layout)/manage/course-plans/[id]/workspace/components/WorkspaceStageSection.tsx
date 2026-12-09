"use client"

import { css, cx } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import {
  createCourseDesignerStageTaskMutation,
  deleteCourseDesignerStageTaskMutation,
  getCoursePlanMembersOptions,
  setCourseDesignerTaskAssigneeMutation,
  updateCourseDesignerStageTaskMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type {
  CourseDesignerCourseStatus,
  CourseDesignerPlanStageTask,
  CourseDesignerPlanStageWithTasks,
} from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { baseTheme } from "@/shared-module/common/styles"
import { announceAfterFocus } from "@/shared-module/common/utils/announceAfterFocus"
import { Button, Disclosure, TextField, useFocusAfterRemoval } from "@/shared-module/components"

import { formatPlanDateRange } from "../../../coursePlanDates"
import { useTaskCompletionToggle } from "../hooks/useTaskCompletionToggle"
import WorkspaceTaskRow, { taskHeadingId, type TaskChanges } from "./WorkspaceTaskRow"

const cardStyles = css`
  background: white;
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-radius: 12px;
  padding: 1.25rem;
  margin-bottom: 1rem;
`

const headerStyles = css`
  font-size: 1.1rem;
  font-weight: 600;
  color: ${baseTheme.colors.gray[800]};
  margin: 0 0 0.5rem 0;
`

const dateRowStyles = css`
  display: flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.9rem;
  color: ${baseTheme.colors.gray[500]};
  margin-bottom: 0.5rem;
`

const dateRangeStyles = css`
  font-size: 0.9rem;
  color: ${baseTheme.colors.gray[500]};
`

const progressBlockStyles = css`
  margin-bottom: 1rem;
`

const progressLabelStyles = css`
  font-size: 0.8rem;
  color: ${baseTheme.colors.gray[500]};
  margin-bottom: 0.35rem;
`

const progressPercentStyles = css`
  color: ${baseTheme.colors.gray[500]};
`

const progressTrackStyles = css`
  height: 6px;
  border-radius: 999px;
  background: ${baseTheme.colors.gray[200]};
  overflow: hidden;
`

const progressFillStyles = css`
  height: 100%;
  border-radius: 999px;
  background: ${baseTheme.colors.green[600]};
  transition: width 200ms ease;
`

const addRowStyles = css`
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
  align-items: center;

  @media (max-width: 30rem) {
    grid-template-columns: minmax(0, 1fr);
  }
`

const taskFieldStyles = css`
  width: 100%;
`

const taskListStyles = css`
  list-style: none;
  padding: 0;
  margin: 0;
`

const completedTasksStyles = css`
  margin-top: 0.25rem;
  border-top: 1px solid ${baseTheme.colors.gray[200]};
`

const emptyTasksStyles = css`
  margin: 0;
  color: ${baseTheme.colors.gray[500]};
  font-size: 0.9rem;
  font-style: italic;
  padding: 0.5rem 0;
`

interface WorkspaceStageSectionProps {
  planId: string
  stage: CourseDesignerPlanStageWithTasks
  courseStatus: CourseDesignerCourseStatus | null
  stageLabel: string
  isActive: boolean
  onInvalidate: () => void
  showStageTitle?: boolean
  /** Archived plans: tasks are shown without controls for changing them. */
  isReadOnly: boolean
}

const NEW_TASK_FIELD_NAME = "newTaskTitle" as const

export default function WorkspaceStageSection({
  planId,
  stage,
  courseStatus,
  stageLabel,
  isActive,
  onInvalidate,
  showStageTitle = true,
  isReadOnly,
}: WorkspaceStageSectionProps) {
  const { t } = useTranslation()
  const {
    control: newTaskControl,
    setValue: setNewTaskValue,
    setFocus: setNewTaskFocus,
    watch: watchNewTask,
  } = useForm<{
    newTaskTitle: string
  }>({
    defaultValues: { newTaskTitle: "" },
  })
  const newTaskTitle = watchNewTask(NEW_TASK_FIELD_NAME) ?? ""

  const createMutation = useToastMutationOptions(
    createCourseDesignerStageTaskMutation(),
    { notify: true, method: "POST" },
    {
      onSuccess: () => {
        setNewTaskValue(NEW_TASK_FIELD_NAME, "")
        onInvalidate()
      },
    },
  )

  const [isCompletedExpanded, setIsCompletedExpanded] = useState(false)
  const { toggleTask, withPendingCompletions, isSaving } = useTaskCompletionToggle(planId, {
    onSettled: onInvalidate,
    onRevert: (taskId, isCompleted) => {
      const title = stage.tasks.find((task) => task.id === taskId)?.title ?? ""
      if (isCompleted) {
        // Expanded so the returning task has a heading to take focus.
        setIsCompletedExpanded(true)
      }
      rememberMoved(taskHeadingId(taskId), () =>
        announceAfterFocus(
          t(
            isCompleted
              ? "course-plans-task-moved-to-completed"
              : "course-plans-task-moved-to-open",
            {
              task: title,
            },
          ),
        ),
      )
    },
  })
  const tasks = withPendingCompletions(stage.tasks)
  // Content, not identity: the overlay and the plan cache update in separate renders.
  const taskOrderKey = tasks.map((task) => `${task.id}:${task.is_completed}`).join(",")

  const editMutation = useToastMutationOptions(
    updateCourseDesignerStageTaskMutation(),
    { notify: true, method: "PATCH" },
    { onSuccess: onInvalidate },
  )

  const assigneeMutation = useToastMutationOptions(
    setCourseDesignerTaskAssigneeMutation(),
    { notify: true, method: "PUT" },
    { onSuccess: onInvalidate },
  )

  const membersQuery = useQuery(getCoursePlanMembersOptions({ path: { plan_id: planId } }))
  const members = membersQuery.data ?? []

  const saveTask = async (taskId: string, changes: TaskChanges) => {
    const path = { plan_id: planId, task_id: taskId }
    if (changes.title !== undefined || changes.description !== undefined) {
      await editMutation.mutateAsync({
        path,
        body: { title: changes.title ?? null, description: changes.description ?? null },
      })
    }
    if (changes.assigneeUserId !== undefined) {
      await assigneeMutation.mutateAsync({
        path,
        body: { assignee_user_id: changes.assigneeUserId },
      })
    }
  }

  // After a delete or a tick, focus the task now at that position, else the new-task field.
  const {
    containerRef: taskListRef,
    remember,
    rememberMoved,
  } = useFocusAfterRemoval<HTMLDivElement>(taskOrderKey, () => setNewTaskFocus(NEW_TASK_FIELD_NAME))

  const deleteMutation = useToastMutationOptions(
    deleteCourseDesignerStageTaskMutation(),
    { notify: true, method: "DELETE" },
    {
      onSuccess: (_data, variables) => {
        const deleted = tasks.find((task) => task.id === variables.path.task_id)
        // Announced after the focus move, which would otherwise cut it.
        remember(taskHeadingId(variables.path.task_id), () =>
          announceAfterFocus(
            t("course-plans-task-deleted", {
              task: deleted?.title ?? "",
            }),
          ),
        )
        onInvalidate()
      },
    },
  )

  // Toggling moves the row between the open list and the completed disclosure, which unmounts it.
  const toggleTaskKeepingFocus = (taskId: string, title: string, isCompleted: boolean) => {
    if (isCompleted) {
      remember(taskHeadingId(taskId), () =>
        announceAfterFocus(t("course-plans-task-moved-to-completed", { task: title })),
      )
    } else {
      // A reopened task lands at its own place among the open tasks.
      rememberMoved(taskHeadingId(taskId), () =>
        announceAfterFocus(t("course-plans-task-moved-to-open", { task: title })),
      )
    }
    return toggleTask(taskId, isCompleted)
  }

  const renderTask = (task: CourseDesignerPlanStageTask) => (
    <WorkspaceTaskRow
      key={task.id}
      task={task}
      members={members}
      courseStatus={courseStatus}
      onSave={(changes) => saveTask(task.id, changes)}
      onToggle={(isCompleted) => toggleTaskKeepingFocus(task.id, task.title, isCompleted)}
      onDelete={() =>
        deleteMutation.mutate({
          path: { plan_id: planId, task_id: task.id },
        })
      }
      isUpdating={isSaving(task.id)}
      isDeleting={deleteMutation.isPending}
      isReadOnly={isReadOnly}
    />
  )

  const openTasks = tasks.filter((task) => !task.is_completed)
  const completedTasks = tasks.filter((task) => task.is_completed)

  const handleAddTask = () => {
    const title = newTaskTitle.trim()
    if (!title) {
      return
    }
    createMutation.mutate({
      body: { title },
      path: { plan_id: planId, stage_id: stage.id },
    })
  }

  return (
    <div className={cardStyles}>
      {showStageTitle && (
        <h2 className={headerStyles}>
          {stageLabel}
          {isActive && (
            <span
              className={css`
                margin-left: 0.5rem;
                font-size: 0.85rem;
                font-weight: 500;
                color: ${baseTheme.colors.green[600]};
              `}
            >
              ({t("course-plans-status-in-progress")})
            </span>
          )}
        </h2>
      )}
      <div className={dateRowStyles}>
        <span>{t("course-plans-phase-timeline")}</span>
        <span className={dateRangeStyles}>
          {formatPlanDateRange(stage.planned_starts_on, stage.planned_ends_on, undefined)}
        </span>
      </div>
      <div className={progressBlockStyles}>
        <div className={progressLabelStyles}>
          {t("course-plans-phase-progress", {
            completed: tasks.filter((task) => task.is_completed).length,
            total: tasks.length,
          })}
          {tasks.length > 0 && (
            <span className={progressPercentStyles}>
              {" "}
              {t("course-plans-phase-progress-percent", {
                percent: Math.round(
                  (tasks.filter((task) => task.is_completed).length / tasks.length) * 100,
                ),
              })}
            </span>
          )}
        </div>
        <div className={progressTrackStyles}>
          <div
            className={cx(
              progressFillStyles,
              css({
                width: `${
                  tasks.length > 0
                    ? (tasks.filter((task) => task.is_completed).length / tasks.length) * 100
                    : 0
                }%`,
              }),
            )}
          />
        </div>
      </div>
      {isReadOnly ? null : (
        <form
          className={addRowStyles}
          onSubmit={(e) => {
            e.preventDefault()
            handleAddTask()
          }}
        >
          <TextField
            id={`stage-task-input-${stage.id}`}
            name={NEW_TASK_FIELD_NAME}
            control={newTaskControl}
            label={t("course-plans-task-placeholder")}
            placeholder={t("course-plans-task-placeholder")}
            className={taskFieldStyles}
          />
          <Button
            type="submit"
            variant="secondary"
            size="medium"
            disabled={createMutation.isPending || !newTaskTitle.trim()}
          >
            {t("course-plans-add-task")}
          </Button>
        </form>
      )}
      <div ref={taskListRef}>
        {tasks.length === 0 ? (
          <p className={emptyTasksStyles}>{t("course-plans-no-tasks")}</p>
        ) : (
          openTasks.length > 0 && (
            <ul className={taskListStyles}>{openTasks.map((task) => renderTask(task))}</ul>
          )
        )}
        {completedTasks.length > 0 && (
          <Disclosure
            variant="plain"
            className={completedTasksStyles}
            title={t("course-plans-completed-tasks-heading", { count: completedTasks.length })}
            expanded={isCompletedExpanded}
            onExpandedChange={setIsCompletedExpanded}
          >
            <ul className={taskListStyles}>{completedTasks.map((task) => renderTask(task))}</ul>
          </Disclosure>
        )}
      </div>
    </div>
  )
}
