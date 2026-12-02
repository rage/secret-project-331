"use client"

import { css } from "@emotion/css"
import React, { useEffect } from "react"
import { Controller, useForm, useWatch } from "react-hook-form"
import { useTranslation } from "react-i18next"

import {
  createChapterMutation as createChapterMutationOptions,
  updateChapterMutation as updateChapterMutationOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import type {
  Chapter,
  ChapterUnlockRule,
  CourseModule,
  NewChapter,
} from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { dateToDateTimeLocalString } from "@/shared-module/common/utils/time"
import { Checkbox, DateTimeLocalField, NumberField, TextField } from "@/shared-module/components"
import { formatPercent, PERCENT_UNIT } from "@/utils/percent"
import { CHAPTER_OVERRIDE_PERCENTAGE_RANGE } from "@/utils/percentageLimits"

import { settingsOfPolicy } from "./moduleCompletionSettings"

const DEFAULT_COLOR = "#000000"
/** Wide enough for the floating label, which the default 7rem input truncates. */
const OVERRIDE_INPUT_WIDTH = "min(20rem, calc(100% - 2rem))"

// Shared with ChapterFormDialog.tsx, whose footer submit button targets this form by id.
export const NEW_CHAPTER_FORM_ID = "new-chapter-form"

interface NewChapterFormProps {
  courseId: string
  onSubmitForm: () => void
  chapterNumber: number
  initialData: Chapter | null
  newRecord: boolean
  /** The module the chapter is in, whose percentages the overrides replace. */
  courseModule: CourseModule | undefined
  /** How the course opens chapters; `null` when it doesn't lock them. */
  chapterUnlockRule: ChapterUnlockRule | null
  /** Reports whether the footer's submit action should be enabled, since that button now lives outside this form. */
  onCanSubmitChange: (canSubmit: boolean) => void
}

interface Fields {
  name: string
  color: string | null
  has_color: boolean
  opens_at: string | null
  has_opens_at: boolean
  deadline: string | null
  has_deadline: boolean
  chapter_number: number
  unlock_points_percentage_override: number | null
  completion_points_percentage_override: number | null
}

const NewChapterForm: React.FC<React.PropsWithChildren<NewChapterFormProps>> = ({
  courseId,
  onSubmitForm,
  chapterNumber,
  initialData,
  newRecord,
  courseModule,
  chapterUnlockRule,
  onCanSubmitChange,
}) => {
  const { t, i18n } = useTranslation()
  const moduleSettings = courseModule ? settingsOfPolicy(courseModule.completion_policy) : null
  const isPerChapterModule = moduleSettings?.requirement_scope === "per_chapter"
  const moduleUnlockPercentage = courseModule?.chapter_unlock_points_percentage ?? null
  const moduleCompletionPercentage = moduleSettings?.chapter_points_percentage_threshold ?? null
  const overrideHelp = (modulePercentage: number | null) =>
    modulePercentage === null
      ? t("chapter-override-help")
      : t("chapter-override-help-with-module-value", {
          percentage: formatPercent(modulePercentage, i18n.language),
        })
  const unlockOverrideHelp = (modulePercentage: number | null) =>
    modulePercentage === null
      ? t("chapter-unlock-override-help")
      : t("chapter-unlock-override-help-with-module-value", {
          percentage: formatPercent(modulePercentage, i18n.language),
        })
  const {
    control,
    handleSubmit,
    formState: { isSubmitting },
  } = useForm<Fields>({
    // oxlint-disable-next-line i18next/no-literal-string
    mode: "onChange",
    defaultValues: {
      name: "",
      color: null,
      chapter_number: chapterNumber,
      ...initialData,
      opens_at: initialData?.opens_at ? dateToDateTimeLocalString(initialData.opens_at) : null,
      deadline: initialData?.deadline ? dateToDateTimeLocalString(initialData.deadline) : null,
      has_color: Boolean(initialData?.color),
      has_opens_at: Boolean(initialData?.opens_at),
      has_deadline: Boolean(initialData?.deadline),
      unlock_points_percentage_override: initialData?.unlock_points_percentage_override ?? null,
      completion_points_percentage_override:
        initialData?.completion_points_percentage_override ?? null,
    },
  })

  // oxlint-disable-next-line i18next/no-literal-string
  const hasColor = useWatch({ name: "has_color", control })
  // oxlint-disable-next-line i18next/no-literal-string
  const hasOpensAt = useWatch({ name: "has_opens_at", control })
  // oxlint-disable-next-line i18next/no-literal-string
  const hasDeadline = useWatch({ name: "has_deadline", control })

  const createChapterMutation = useToastMutationOptions(
    createChapterMutationOptions(),
    { notify: true, method: "POST" },
    { onSuccess: () => onSubmitForm() },
  )
  const updateChapterMutation = useToastMutationOptions(
    updateChapterMutationOptions(),
    { notify: true, method: "PUT" },
    { onSuccess: () => onSubmitForm() },
  )
  const isPending = createChapterMutation.isPending || updateChapterMutation.isPending
  const canSubmit = !isSubmitting && !isPending

  useEffect(() => {
    onCanSubmitChange(canSubmit)
  }, [canSubmit, onCanSubmitChange])

  const submitForm = async (data: NewChapter) => {
    if (newRecord) {
      await createChapterMutation.mutateAsync({
        body: {
          ...data,
          // Temp solution to retain module information without having a way to edit modules in frontend yet.
          course_module_id: initialData?.course_module_id ?? null,
        },
      })
      return
    }

    if (!initialData?.id) {
      throw new Error("No id for chapter")
    }

    await updateChapterMutation.mutateAsync({
      path: {
        chapter_id: initialData.id,
      },
      body: {
        ...data,
        course_module_id: initialData.course_module_id,
      },
    })
  }

  return (
    <form
      id={NEW_CHAPTER_FORM_ID}
      onSubmit={handleSubmit(async (data) => {
        await submitForm({
          course_id: courseId,
          name: data.name,
          color: data.has_color ? data.color : null,
          chapter_number: chapterNumber,
          front_page_id: null,
          opens_at:
            data.has_opens_at && data.opens_at ? new Date(data.opens_at).toISOString() : null,
          deadline:
            data.has_deadline && data.deadline ? new Date(data.deadline).toISOString() : null,
          course_module_id: null,
          unlock_points_percentage_override: data.unlock_points_percentage_override,
          completion_points_percentage_override: data.completion_points_percentage_override,
        })
      })}
      className={css`
        padding: 1rem 0;
      `}
    >
      <div
        className={css`
          display: grid;
          gap: var(--space-4);
        `}
      >
        <TextField
          isRequired
          name="name"
          control={control}
          label={t("text-field-label-name")}
          rules={{ required: t("required-field") }}
        />
        <TextField
          name="chapter_number"
          control={control}
          label={t("text-field-label-chapter-number")}
          type="number"
          isDisabled={!newRecord}
          rules={{ required: t("required-field") }}
        />
        <Checkbox
          name="has_color"
          control={control}
          label={t("set-field-value", { name: t("input-field-chapter-color") })}
        />
        {hasColor && (
          <Controller
            name="color"
            control={control}
            render={({ field }) => (
              <label
                className={css`
                  display: flex;
                  align-items: center;
                  gap: var(--space-3);
                `}
              >
                <input
                  type="color"
                  name={field.name}
                  ref={field.ref}
                  onBlur={field.onBlur}
                  value={field.value ?? DEFAULT_COLOR}
                  onChange={(event) => field.onChange(event.target.value)}
                  className={css`
                    width: 3rem;
                    height: 2.5rem;
                    padding: 0;
                    cursor: pointer;
                  `}
                />
                {t("input-field-chapter-color")}
              </label>
            )}
          />
        )}
        <Checkbox
          name="has_opens_at"
          control={control}
          label={t("set-field-value", { name: t("label-opens-at") })}
        />
        {hasOpensAt && (
          <DateTimeLocalField
            name="opens_at"
            control={control}
            data-testid="chapter-opens-at-field"
            label={t("label-opens-at")}
          />
        )}
        <Checkbox
          name="has_deadline"
          control={control}
          label={t("set-field-value", { name: t("label-deadline") })}
        />
        {hasDeadline && (
          <DateTimeLocalField
            name="deadline"
            control={control}
            data-testid="chapter-deadline-field"
            label={t("label-deadline")}
          />
        )}
        <NumberField
          name="unlock_points_percentage_override"
          control={control}
          label={t("label-chapter-unlock-points-percentage-override")}
          description={
            chapterUnlockRule === null
              ? t("chapter-unlock-override-disabled-no-locking")
              : unlockOverrideHelp(moduleUnlockPercentage)
          }
          isDisabled={chapterUnlockRule === null}
          unit={PERCENT_UNIT}
          inputWidth={OVERRIDE_INPUT_WIDTH}
          minValue={CHAPTER_OVERRIDE_PERCENTAGE_RANGE.min}
          maxValue={CHAPTER_OVERRIDE_PERCENTAGE_RANGE.max}
          step={1}
        />
        <NumberField
          name="completion_points_percentage_override"
          control={control}
          label={t("label-chapter-completion-points-percentage-override")}
          description={
            isPerChapterModule
              ? overrideHelp(moduleCompletionPercentage)
              : t("chapter-completion-override-disabled-overall")
          }
          isDisabled={!isPerChapterModule}
          unit={PERCENT_UNIT}
          inputWidth={OVERRIDE_INPUT_WIDTH}
          minValue={CHAPTER_OVERRIDE_PERCENTAGE_RANGE.min}
          maxValue={CHAPTER_OVERRIDE_PERCENTAGE_RANGE.max}
          step={1}
        />
      </div>
    </form>
  )
}

export default NewChapterForm
