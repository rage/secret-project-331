"use client"

import styled from "@emotion/styled"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import { parseISO } from "date-fns"
import React, { useEffect } from "react"
import { FormProvider, useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import CourseClosingFields from "@/components/course-closing/CourseClosingFields"
import { useOrganizationClosingSuccessorCandidates } from "@/components/course-closing/useClosingSuccessorCandidates"
import AudienceAndPrerequisiteFields, {
  type AudienceAndPrerequisiteValues,
} from "@/components/forms/AudienceAndPrerequisiteFields"
import {
  getCourseAudiencesOptions,
  getCourseAudiencesQueryKey,
  getCoursePrerequisitesOptions,
  getCoursePrerequisitesQueryKey,
} from "@/generated/api/@tanstack/react-query.generated"
import { updateCourse } from "@/generated/api/sdk.generated"
import type {
  ChapterUnlockRule,
  Course,
  CourseAudience,
  CoursePrerequisite,
  UpdateCourseData,
} from "@/generated/api/types.generated"
import OnlyRenderIfPermissions from "@/shared-module/common/components/OnlyRenderIfPermissions"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { formatDateForDateTimeLocalInputs } from "@/shared-module/common/utils/time"
import {
  Checkbox,
  Dialog,
  ErrorNotice,
  NumberField,
  Spinner,
  TextArea,
  TextField,
} from "@/shared-module/components"

import AiPolicyFields from "./AiPolicyFields"
import ChapterOpeningFields from "./ChapterOpeningFields"
import ExerciseNumberingFields from "./ExerciseNumberingFields"

const FieldContainer = styled.div`
  margin-bottom: 1rem;
`

interface EditCourseFormProps {
  course: Course
  onSubmitForm: () => void
  open: boolean
  onClose: () => void
}

type CourseUpdateBody = UpdateCourseData["body"]

/** The settings form's one choice for `chapter_locking_enabled` and `chapter_unlock_rule`. */
export type ChapterOpening = "all_open" | ChapterUnlockRule

const ALL_OPEN: ChapterOpening = "all_open"

export type EditCourseFormValues = Omit<CourseUpdateBody, "audiences" | "prerequisites"> &
  AudienceAndPrerequisiteValues & {
    set_course_closed_at: boolean
    chapter_opening: ChapterOpening
  }

const toAudienceValues = (audiences: CourseAudience[]) =>
  audiences.map(({ id, course_id, audience }) => ({ id, course_id, audience }))

const toPrerequisiteValues = (prerequisites: CoursePrerequisite[]) =>
  prerequisites.map(({ id, course_id, prerequisite }) => ({ id, course_id, prerequisite }))

const buildFormValues = (
  course: Course,
  lists: AudienceAndPrerequisiteValues,
): EditCourseFormValues => ({
  name: course.name,
  description: course.description ?? null,
  is_draft: course.is_draft,
  is_test_mode: course.is_test_mode,
  is_unlisted: course.is_unlisted,
  can_add_chatbot: course.can_add_chatbot,
  is_joinable_by_code_only: course.is_joinable_by_code_only,
  ask_marketing_consent: course.ask_marketing_consent,
  chapter_locking_enabled: course.chapter_locking_enabled,
  chapter_unlock_rule: course.chapter_unlock_rule,
  chapter_opening: course.chapter_locking_enabled ? course.chapter_unlock_rule : ALL_OPEN,
  flagged_answers_threshold: course.flagged_answers_threshold ?? 3,
  flagged_answers_skip_manual_review_and_allow_retry:
    course.flagged_answers_skip_manual_review_and_allow_retry,
  closed_at: course.closed_at ? (formatDateForDateTimeLocalInputs(course.closed_at) ?? null) : null,
  closed_additional_message: course.closed_additional_message ?? null,
  closed_course_successor_id: course.closed_course_successor_id ?? null,
  set_course_closed_at: Boolean(course.closed_at),
  ai_policy: course.ai_policy,
  course_material_ai_instructions: course.course_material_ai_instructions ?? null,
  exercise_numbering: course.exercise_numbering,
  ...lists,
})

const EditCourseForm: React.FC<React.PropsWithChildren<EditCourseFormProps>> = ({
  course,
  onSubmitForm,
  open,
  onClose,
}) => {
  const { t } = useTranslation()
  const queryClient = useQueryClient()

  const audiencesQuery = useQuery({
    ...getCourseAudiencesOptions({ path: { course_id: course.id } }),
    enabled: open,
  })
  const prerequisitesQuery = useQuery({
    ...getCoursePrerequisitesOptions({ path: { course_id: course.id } }),
    enabled: open,
  })
  const audiences = audiencesQuery.data
  const prerequisites = prerequisitesQuery.data
  // Cached lists can be stale, and saving them would overwrite newer ones.
  const areAudiencesAndPrerequisitesLoaded =
    audiencesQuery.isSuccess &&
    prerequisitesQuery.isSuccess &&
    !audiencesQuery.isFetching &&
    !prerequisitesQuery.isFetching

  const methods = useForm<EditCourseFormValues>({
    defaultValues: buildFormValues(course, {
      audiences: toAudienceValues(audiences ?? []),
      prerequisites: toPrerequisiteValues(prerequisites ?? []),
    }),
  })

  const { control, handleSubmit, watch, reset, resetField, getValues } = methods

  useEffect(() => {
    reset(
      buildFormValues(course, {
        audiences: getValues("audiences"),
        prerequisites: getValues("prerequisites"),
      }),
    )
  }, [course, reset, getValues])

  // Only the lists: the user may already be editing the other fields when these arrive.
  useEffect(() => {
    if (audiences) {
      resetField("audiences", { defaultValue: toAudienceValues(audiences) })
    }
  }, [audiences, resetField])

  useEffect(() => {
    if (prerequisites) {
      resetField("prerequisites", { defaultValue: toPrerequisiteValues(prerequisites) })
    }
  }, [prerequisites, resetField])

  const draftStatus = watch("is_draft")
  const closingCandidates = useOrganizationClosingSuccessorCandidates(course.organization_id, open)

  const updateCourseMutation = useToastMutation(
    async (data: EditCourseFormValues) => {
      let unlisted = data.is_unlisted
      if (data.is_draft) {
        // Course cannot be unlisted if it is a draft. Draft courses are not displayed to students.
        unlisted = false
      }
      await updateCourse({
        body: {
          name: data.name,
          ...omitUndefined({ description: data.description }),
          is_draft: data.is_draft,
          is_test_mode: data.is_test_mode,
          is_unlisted: unlisted,
          can_add_chatbot: data.can_add_chatbot,
          is_joinable_by_code_only: data.is_joinable_by_code_only,
          ask_marketing_consent: data.ask_marketing_consent,
          chapter_locking_enabled: data.chapter_opening !== ALL_OPEN,
          chapter_unlock_rule:
            data.chapter_opening === ALL_OPEN ? course.chapter_unlock_rule : data.chapter_opening,
          flagged_answers_threshold: data.flagged_answers_threshold,
          flagged_answers_skip_manual_review_and_allow_retry:
            data.flagged_answers_skip_manual_review_and_allow_retry,
          closed_at: data.set_course_closed_at
            ? data.closed_at
              ? parseISO(data.closed_at).toISOString()
              : null
            : null,
          closed_additional_message: data.closed_additional_message || null,
          closed_course_successor_id: data.closed_course_successor_id || null,
          ai_policy: data.ai_policy,
          exercise_numbering: data.exercise_numbering,
          ...omitUndefined({
            course_material_ai_instructions: data.course_material_ai_instructions,
          }),
          audiences: data.audiences,
          prerequisites: data.prerequisites,
        },
        path: {
          course_id: course.id,
        },
      })
      await Promise.all([
        queryClient.invalidateQueries({
          queryKey: getCourseAudiencesQueryKey({ path: { course_id: course.id } }),
        }),
        queryClient.invalidateQueries({
          queryKey: getCoursePrerequisitesQueryKey({ path: { course_id: course.id } }),
        }),
      ])
      onSubmitForm()
      onClose()
    },
    // The refusals explain what to change, which is too long for a toast.
    { method: "PUT", notify: true, isErrorHandledByCaller: () => true },
  )

  const onSubmit = handleSubmit((data) => {
    updateCourseMutation.mutate(data)
  })

  return (
    <FormProvider {...methods}>
      <Dialog
        open={open}
        onClose={onClose}
        title={t("edit-course")}
        actions={[
          {
            onClick: () => void onSubmit(),
            label: t("button-text-update"),
            variant: "primary",
            disabled: updateCourseMutation.isPending || !areAudiencesAndPrerequisitesLoaded,
          },
        ]}
      >
        <div>
          {updateCourseMutation.isError && (
            <FieldContainer>
              <ErrorNotice error={updateCourseMutation.error} headingLevel={3} />
            </FieldContainer>
          )}
          <FieldContainer>
            <TextField
              isRequired
              name="name"
              control={control}
              label={t("text-field-label-name")}
              rules={{ required: t("required-field") }}
            />
          </FieldContainer>
          <FieldContainer>
            <TextArea
              name="description"
              control={control}
              label={t("text-field-label-description")}
            />
          </FieldContainer>
          {audiencesQuery.isError && <ErrorNotice error={audiencesQuery.error} headingLevel={3} />}
          {prerequisitesQuery.isError && (
            <ErrorNotice error={prerequisitesQuery.error} headingLevel={3} />
          )}
          {areAudiencesAndPrerequisitesLoaded ? (
            <AudienceAndPrerequisiteFields courseId={course.id} />
          ) : (
            !audiencesQuery.isError &&
            !prerequisitesQuery.isError && <Spinner label={t("loading")} />
          )}
          <FieldContainer>
            <Checkbox name="is_draft" control={control} label={t("draft")} />
          </FieldContainer>

          {!draftStatus && (
            <FieldContainer>
              <Checkbox name="is_unlisted" control={control} label={t("unlisted")} />
            </FieldContainer>
          )}
          <FieldContainer>
            <Checkbox name="is_test_mode" control={control} label={t("test-course")} />
          </FieldContainer>
          <OnlyRenderIfPermissions
            action={{ type: "teach" }}
            resource={{ type: "global_permissions" }}
          >
            <FieldContainer>
              <Checkbox name="can_add_chatbot" control={control} label={t("can-enable-chatbot")} />
            </FieldContainer>
          </OnlyRenderIfPermissions>
          <FieldContainer>
            <Checkbox
              name="is_joinable_by_code_only"
              control={control}
              label={t("joinable-by-code-only")}
            />
          </FieldContainer>
          <FieldContainer>
            <Checkbox
              name="ask_marketing_consent"
              control={control}
              label={t("label-ask-for-marketing-consent")}
            />
          </FieldContainer>
          <ChapterOpeningFields />
          <ExerciseNumberingFields savedNumbering={course.exercise_numbering} />
          <FieldContainer>
            <NumberField
              minValue={0}
              step={1}
              name="flagged_answers_threshold"
              control={control}
              label={t("label-threshold-to-move-flagged-answer-to-manual-review")}
              isRequired
              rules={{
                required: t("required-field"),
                min: { value: 0, message: t("threshold-must-be-non-negative") },
              }}
            />
          </FieldContainer>
          <FieldContainer>
            <Checkbox
              name="flagged_answers_skip_manual_review_and_allow_retry"
              control={control}
              label={t("label-flagged-answers-skip-manual-review-and-allow-retry")}
            />
          </FieldContainer>

          <AiPolicyFields />

          <CourseClosingFields
            candidates={closingCandidates.candidates}
            isLoadingCandidates={closingCandidates.isLoading}
            currentCourseId={course.id}
            currentOrganizationId={course.organization_id}
            currentLanguageCode={course.language_code}
          />
        </div>
      </Dialog>
    </FormProvider>
  )
}

export default EditCourseForm
