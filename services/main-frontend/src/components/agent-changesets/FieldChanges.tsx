"use client"

import { css } from "@emotion/css"
import type { TFunction } from "i18next"
import React from "react"
import { useTranslation } from "react-i18next"

import { aiPolicyLabel } from "@/app/(layout)/manage/courses/[id]/overview/EditCourseForm/AiPolicyFields"
import { exerciseNumberingLabel } from "@/app/(layout)/manage/courses/[id]/overview/EditCourseForm/ExerciseNumberingFields"
import {
  describePerChapterRequirement,
  perChapterRequirementPhrase,
} from "@/components/course-progress/progressText"
import type {
  ChapterUnlockRule,
  CompletionPolicy,
  CreditRegistrationRoute,
  EntityField,
  ExamRequirement,
  FieldChange,
  FieldValue,
} from "@/generated/api/types.generated"
import { baseTheme, fontWeights } from "@/shared-module/common/styles"
import { dateToString } from "@/shared-module/common/utils/time"
import { EmptyValue, Table, type TableColumnDef, formatPercent } from "@/shared-module/components"
import type { Block } from "@/types/courseMaterialBlock"

import BeforeAfterTabs from "./BeforeAfterTabs"
import BlockChanges from "./BlockChanges"
import { DIFF_SIDE, type DiffSide } from "./blockDiff"
import { StagedBlocks } from "./StagedPageContent"
import { useEntityName } from "./useEntityName"

const COLUMN_ID = {
  FIELD: "field",
  BEFORE: "before",
  AFTER: "after",
} as const

function fieldLabels(t: TFunction): Record<EntityField, string> {
  return {
    title: t("agent-field-title"),
    url_path: t("agent-field-url-path"),
    hidden: t("agent-field-hidden"),
    chapter_id: t("agent-field-chapter"),
    order_number: t("agent-field-order-number"),
    name: t("agent-field-name"),
    color: t("agent-field-color"),
    chapter_number: t("agent-field-chapter-number"),
    course_module_id: t("agent-field-module"),
    front_page_id: t("heading-chapter-front-page"),
    opens_at: t("agent-field-opens-at"),
    deadline: t("agent-field-deadline"),
    chapter_image_path: t("agent-field-chapter-image"),
    unlock_points_percentage_override: t("label-chapter-unlock-points-percentage-override"),
    completion_points_percentage_override: t("label-chapter-completion-points-percentage-override"),
    completion_policy: t("agent-field-completion-policy"),
    exam_requirement: t("agent-field-exam-requirement"),
    exam_location_description: t("agent-field-exam-location"),
    certification_enabled: t("enable-module-completion-certificates"),
    uh_course_code: t("agent-field-course-code"),
    ects_credits: t("agent-field-ects-credits"),
    completion_registration_link_override: t("completion-registration-link"),
    credit_registration_route: t("agent-field-credit-registration-route"),
    chapter_unlock_points_percentage: t("agent-field-chapter-unlock-points-percentage"),
    description: t("agent-field-description"),
    is_draft: t("agent-field-is-draft"),
    is_test_mode: t("agent-field-is-test-mode"),
    is_unlisted: t("agent-field-is-unlisted"),
    can_add_chatbot: t("can-enable-chatbot"),
    is_joinable_by_code_only: t("joinable-by-code-only"),
    ask_marketing_consent: t("label-ask-for-marketing-consent"),
    flagged_answers_threshold: t("label-threshold-to-move-flagged-answer-to-manual-review"),
    flagged_answers_skip_manual_review_and_allow_retry: t(
      "label-flagged-answers-skip-manual-review-and-allow-retry",
    ),
    closed_at: t("course-closing-time-label"),
    closed_additional_message: t("course-closing-note-label"),
    closed_course_successor_id: t("course-closing-successor-label"),
    chapter_locking_enabled: t("agent-field-chapter-locking"),
    chapter_unlock_rule: t("label-chapter-opening"),
    ai_policy: t("ai-policy-label"),
    exercise_numbering: t("label-exercise-numbering"),
    course_material_ai_instructions: t("course-material-ai-instructions-label"),
    base_module_completion_requires_n_submodule_completions: t(
      "agent-field-required-module-completions",
    ),
    audiences: t("audiences-fieldset-title"),
    term: t("agent-field-term"),
    definition: t("agent-field-definition"),
    citation_key: t("agent-field-citation-key"),
    reference: t("agent-field-reference"),
    review_instructions: t("agent-field-review-instructions"),
    exercise_name: t("agent-field-exercise-name"),
    exercise_deadline: t("agent-field-exercise-deadline"),
    exercise_teacher_reviews_answer_after_locking: t(
      "agent-field-exercise-teacher-reviews-answer-after-locking",
    ),
    task_instructions: t("agent-field-task-instructions"),
    review_config: t("agent-field-review-config"),
    exercise_tasks: t("agent-field-exercise-tasks"),
    task_exercise_type: t("agent-field-task-exercise-type"),
    task_private_spec: t("agent-field-task-private-spec"),
    task_repository_exercise: t("agent-field-task-repository-exercise"),
  }
}

function completionPolicyText(
  policy: CompletionPolicy,
  t: TFunction,
  formatPercentage: (percentage: number) => string,
): string {
  switch (policy.method) {
    case "not_decided":
      return t("pass-method-not-decided")
    case "teacher_adds":
      return t("pass-method-teacher-adds")
  }
  const requirements: string[] = []
  const points = policy.number_of_points_treshold
  if (typeof points === "number") {
    requirements.push(t("agent-completion-points", { count: points }))
  }
  const exercises = policy.number_of_exercises_attempted_treshold
  if (typeof exercises === "number") {
    requirements.push(t("agent-completion-exercises-attempted", { count: exercises }))
  }
  const perChapter = describePerChapterRequirement(
    policy.per_chapter?.points_percentage,
    policy.per_chapter?.exercises_attempted_percentage,
    formatPercentage,
    perChapterRequirementPhrase(t),
  )
  if (perChapter !== null) {
    requirements.push(perChapter)
  }
  if (requirements.length === 0) {
    return policy.method === "by_exam" ? t("pass-method-by-exam") : t("pass-method-by-requirements")
  }
  return policy.method === "by_exam"
    ? t("agent-completion-by-exam-with", { requirements: requirements.join(", ") })
    : t("agent-completion-by-requirements-with", { requirements: requirements.join(", ") })
}

function chapterUnlockRuleText(rule: ChapterUnlockRule, t: TFunction): string {
  switch (rule) {
    case "lock_previous":
      return t("chapter-opening-lock-previous")
    case "points_in_previous":
      return t("chapter-opening-points-in-previous")
  }
}

function examRequirementText(requirement: ExamRequirement, t: TFunction): string {
  switch (requirement) {
    case "none":
      return t("agent-exam-requirement-none")
    case "platform":
      return t("exam-location-platform")
    case "examinarium":
      return t("exam-location-examinarium")
    case "elsewhere":
      return t("exam-location-elsewhere")
  }
}

function creditRegistrationRouteText(route: CreditRegistrationRoute, t: TFunction): string {
  switch (route) {
    case "platform":
      return t("route-platform")
    case "external":
      return t("route-external-outside-exam")
    case "certificate_only":
      return t("route-certificate-only")
  }
}

/** A field is unique per entity, except exercise fields, which repeat per exercise and task. */
function changeKey(change: FieldChange): string {
  return [change.field, change.exercise?.exercise_id, change.exercise?.task_id].join(":")
}

function isBlocksChange(change: FieldChange): boolean {
  return change.before?.type === "blocks" || change.after?.type === "blocks"
}

function blocksOf(value: FieldValue | null | undefined): Block<unknown>[] {
  return value?.type === "blocks" && Array.isArray(value.value)
    ? (value.value as Block<unknown>[])
    : []
}

const renderBlocks = (blocks: Block<unknown>[]) => (
  <StagedBlocks blocks={blocks} isConstrainedToContainer embeddedUnderHeadingLevel={4} />
)

const BlocksChange: React.FC<{ change: FieldChange; label: string }> = ({ change, label }) => {
  const beforeBlocks = blocksOf(change.before)
  const afterBlocks = blocksOf(change.after)
  const isEdit = beforeBlocks.length > 0 && afterBlocks.length > 0
  const column = (blocks: Block<unknown>[], side: DiffSide) => {
    if (blocks.length === 0) {
      return (
        <p>
          <EmptyValue />
        </p>
      )
    }
    return isEdit ? (
      <BlockChanges
        before={beforeBlocks}
        after={afterBlocks}
        side={side}
        renderBlocks={renderBlocks}
      />
    ) : (
      renderBlocks(blocks)
    )
  }
  return (
    <section data-testid="agent-blocks-change" aria-label={label}>
      <h4
        className={css`
          font-size: 1rem;
          font-weight: ${fontWeights.semibold};
          color: ${baseTheme.colors.gray[700]};
          margin: 0 0 0.5rem 0;
        `}
      >
        {label}
      </h4>
      <BeforeAfterTabs
        changes={isEdit ? column(afterBlocks, DIFF_SIDE.CHANGES) : undefined}
        before={column(beforeBlocks, DIFF_SIDE.BEFORE)}
        after={column(afterBlocks, DIFF_SIDE.AFTER)}
        data-testid-prefix="agent-blocks"
      />
    </section>
  )
}

interface FieldChangesProps {
  changes: FieldChange[]
  caption: string
}

/** Field by field what a change does to an entity: chapters, modules, settings, glossary. */
const FieldChanges: React.FC<FieldChangesProps> = ({ changes, caption }) => {
  const { t, i18n } = useTranslation()
  const entityName = useEntityName()
  if (changes.length === 0) {
    return null
  }
  const labels = fieldLabels(t)
  const tableChanges = changes.filter((change) => !isBlocksChange(change))
  const blocksChanges = changes.filter((change) => isBlocksChange(change))
  const blocksChangeLabel = (change: FieldChange): string => {
    const field = labels[change.field]
    if (!change.exercise) {
      return field
    }
    const {
      exercise_id: exerciseId,
      exercise_name: exerciseName,
      task_id: taskId,
    } = change.exercise
    if (!taskId) {
      return t("agent-exercise-field-label", { exercise: exerciseName, field })
    }
    const sameExerciseTasks = blocksChanges.filter(
      (other) => other.field === change.field && other.exercise?.exercise_id === exerciseId,
    )
    return sameExerciseTasks.length > 1
      ? t("agent-exercise-field-label-task", {
          exercise: exerciseName,
          field,
          number: sameExerciseTasks.indexOf(change) + 1,
        })
      : t("agent-exercise-field-label", { exercise: exerciseName, field })
  }
  const valueText = (value: FieldValue | null | undefined): React.ReactNode => {
    if (!value) {
      return <EmptyValue />
    }
    switch (value.type) {
      case "text":
        return value.value
      case "number":
        return String(value.value)
      case "bool":
        return value.value ? t("yes") : t("no")
      case "date_time":
        return dateToString(value.value)
      case "reference":
        return entityName(value.value)
      case "text_list":
        return value.value.length > 0 ? value.value.join(", ") : <EmptyValue />
      case "completion_policy":
        return completionPolicyText(value.value, t, (percentage) =>
          formatPercent(percentage, i18n.language),
        )
      case "exam_requirement":
        return examRequirementText(value.value, t)
      case "credit_registration_route":
        return creditRegistrationRouteText(value.value, t)
      case "ai_policy":
        return aiPolicyLabel(value.value, t)
      case "exercise_numbering":
        return exerciseNumberingLabel(value.value, t)
      case "chapter_unlock_rule":
        return chapterUnlockRuleText(value.value, t)
      case "blocks":
        return <EmptyValue />
      case "review_config":
        return value.value === "course_default"
          ? t("agent-review-config-course-default")
          : t("agent-review-config-own")
    }
  }
  const valueColumn = (
    id: string,
    header: string,
    valueOf: (change: FieldChange) => FieldValue | null | undefined,
  ): TableColumnDef<FieldChange> => ({
    id,
    header,
    meta: { grow: true, breakAnywhere: true },
    cell: ({ row }) => (
      <span
        className={css`
          white-space: pre-wrap;
        `}
      >
        {valueText(valueOf(row.original))}
      </span>
    ),
  })
  const table = tableChanges.length > 0 && (
    <Table
      caption={caption}
      data-testid="agent-field-changes"
      // oxlint-disable-next-line i18next/no-literal-string
      responsive="stack"
      rows={tableChanges}
      rowKey={changeKey}
      columns={[
        {
          id: COLUMN_ID.FIELD,
          header: t("agent-field"),
          cell: ({ row: { original: change } }) =>
            change.exercise
              ? t("agent-exercise-field-label", {
                  exercise: change.exercise.exercise_name,
                  field: labels[change.field],
                })
              : labels[change.field],
          meta: { nowrap: true },
        },
        valueColumn(COLUMN_ID.BEFORE, t("agent-before"), (change) => change.before),
        valueColumn(COLUMN_ID.AFTER, t("agent-after"), (change) => change.after),
      ]}
    />
  )
  return (
    <>
      {table}
      {blocksChanges.map((change) => (
        <BlocksChange key={changeKey(change)} change={change} label={blocksChangeLabel(change)} />
      ))}
    </>
  )
}

export default FieldChanges
