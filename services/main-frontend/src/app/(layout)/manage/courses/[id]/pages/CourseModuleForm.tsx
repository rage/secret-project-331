"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { Trash } from "@vectopus/atlas-icons-react"
import React, { useEffect, useMemo, useRef, useState } from "react"
import { FormProvider, useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { CREDIT_REGISTRATION_NS, TONE } from "@/components/credit-registration/constants"
import CreditRegistrationConfigCallout, {
  hasCreditRegistrationConfigProblem,
} from "@/components/credit-registration/CreditRegistrationConfigCallout"
import InlineParts from "@/components/credit-registration/InlineParts"
import { registersCredits } from "@/components/credit-registration/registersCredits"
import TeacherSisuSetupCallout from "@/components/credit-registration/sisu/TeacherSisuSetupCallout"
import { getCourseExercisesOptions } from "@/generated/api/@tanstack/react-query.generated"
import type {
  CompletionMethod,
  Course,
  CourseModuleCreditRegistrationConfig,
  Exercise,
  LinkedExam,
  SisuSetupProblem,
} from "@/generated/api/types.generated"
import {
  Stack,
  Badge,
  Button,
  Select,
  TextField,
  useToggleFocus,
  Card,
  sectionHeadingCss,
  metaCss,
  subheadingCss,
} from "@/shared-module/components"

import type { ModuleView } from "./CourseModules"
import type { ModuleCompletionLinks, ModuleTotals } from "./ModuleCompletionFields"
import ModuleCompletionFields, { fieldRowCss } from "./ModuleCompletionFields"
import type { CourseModuleFormFields, CourseModuleFormState } from "./moduleCompletionForm"
import { formFieldsOf, formStateOf, lacksRequirement } from "./moduleCompletionForm"

const NO_SISU_SETUP_PROBLEMS: readonly SisuSetupProblem[] = []

const FIRST_CONTROL_SELECTOR = "input:not([type=hidden]), select, button"

/** A card that is filling in a module that does not exist yet, or editing one that does. */
export type CourseModuleFormMode = "create" | "edit"

interface Props {
  mode: CourseModuleFormMode
  /** In create mode a blank module carrying the id the new module will be saved under. */
  module: ModuleView
  chapters: number[]
  creditRegistrationConfig: CourseModuleCreditRegistrationConfig | undefined
  linkedExams: LinkedExam[]
  courseId: string
  course: Course
  /** For placing the course's exercises in chapters, to total up the module's. */
  chapterNumberById: ReadonlyMap<string, number>
  links: ModuleCompletionLinks
  /** See `ModuleCompletionFields`. */
  canToggleCertificates: boolean
  /** The module's course code's confirmed Sisu setup problems. */
  sisuSetupProblems?: readonly SisuSetupProblem[] | undefined
  /** Whether the module carries edits that the page-level save has not sent yet. */
  hasUnsavedChanges?: boolean
  onSubmitForm: (id: string, fields: CourseModuleFormFields) => void
  onDeleteModule?: (id: string) => void
  /** Closes a create card, and leaves edit mode without saving. */
  onCancel?: () => void
  /** Shown inside the collapsed card, under the summary: the module's chapters and its registrations. */
  children?: React.ReactNode
}

/** Flags what is missing as the teacher edits, rather than only on save. */
const VALIDATE_ON_CHANGE = "onChange" as const

const headerCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
  align-items: center;
  justify-content: space-between;
`

const headerTitleCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
  align-items: center;
  flex: 1 1 auto;
  min-width: 0;
`

const groupCss = css`
  display: grid;
  gap: var(--space-4);
  padding: 0;
  border: 0;
`

const deleteButtonCss = css`
  color: var(--color-red-600);
`

const actionsCss = css`
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: var(--space-3);
  /* Stays right-aligned on its own line when the title above wraps and pushes it off headerCss's row. */
  margin-left: auto;
`

const makeDefaultValues = (module: ModuleView, chapters: number[]): CourseModuleFormState =>
  formStateOf(
    module,
    module.firstChapter ?? chapters[0] ?? 1,
    module.lastChapter ?? chapters.at(-1) ?? 1,
  )

const totalsOf = (
  exercises: Exercise[],
  chapterNumberById: ReadonlyMap<string, number>,
  firstChapter: number,
  lastChapter: number,
): ModuleTotals => {
  const chaptersWithExercises = new Set<number>()
  const totals = exercises.reduce(
    (sum, exercise) => {
      const chapterNumber = exercise.chapter_id
        ? chapterNumberById.get(exercise.chapter_id)
        : undefined
      if (
        chapterNumber === undefined ||
        chapterNumber < firstChapter ||
        lastChapter < chapterNumber
      ) {
        return sum
      }
      chaptersWithExercises.add(chapterNumber)
      return {
        exercises: sum.exercises + 1,
        points: sum.points + exercise.score_maximum,
      }
    },
    { exercises: 0, points: 0 },
  )
  return { ...totals, chaptersWithExercises: chaptersWithExercises.size }
}

const COMPLETION_METHOD_LABEL_KEYS = {
  not_decided: "pass-method-not-decided",
  by_requirements: "pass-method-by-requirements",
  by_exam: "pass-method-by-exam",
  teacher_adds: "pass-method-teacher-adds",
} as const satisfies Record<CompletionMethod, string>

/** What the collapsed card says about a module, so "is this set up right?" needs no editor. */
const CollapsedSummary: React.FC<{ module: ModuleView }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const parts: string[] = [t(COMPLETION_METHOD_LABEL_KEYS[module.completion_method])]
  if (module.uh_course_code) {
    parts.push(module.uh_course_code)
  }
  if (module.ects_credits !== null) {
    parts.push(t("module-summary-credits", { count: module.ects_credits }))
  }
  if (module.credit_registration_route === "certificate_only") {
    parts.push(t("route-certificate-only"))
  } else if (module.credit_registration_route === "external") {
    parts.push(t("module-summary-registered-outside"))
  } else if (!module.completion_registration_link_override?.trim()) {
    parts.push(t("module-summary-no-registration-link"))
  }
  return (
    <p className={metaCss}>
      <InlineParts parts={parts} />
    </p>
  )
}

/**
 * One module's settings, whether it exists yet or not.
 *
 * The same card creates and edits, so a module can be given its completion settings at birth.
 */
const CourseModuleForm: React.FC<Props> = ({
  mode,
  module,
  chapters,
  creditRegistrationConfig,
  linkedExams,
  courseId,
  course,
  chapterNumberById,
  links,
  canToggleCertificates,
  sisuSetupProblems = NO_SISU_SETUP_PROBLEMS,
  hasUnsavedChanges = false,
  onSubmitForm,
  onDeleteModule,
  onCancel,
  children,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const isCreate = mode === "create"
  const [editing, setEditing] = useState(isCreate)
  const formRef = useRef<HTMLFormElement>(null)
  const editButtonRef = useToggleFocus(editing, () =>
    formRef.current?.querySelector<HTMLElement>(FIRST_CONTROL_SELECTOR)?.focus(),
  )
  const form = useForm<CourseModuleFormState>({
    mode: VALIDATE_ON_CHANGE,
    defaultValues: makeDefaultValues(module, chapters),
  })
  const {
    control,
    handleSubmit,
    formState: { isValid, isSubmitting },
    reset,
    watch,
  } = form
  useEffect(() => {
    reset(makeDefaultValues(module, chapters))
  }, [reset, module, chapters])

  const formState = watch()
  const starts = Number(formState.starts)
  const ends = Number(formState.ends)
  const hasNoRequirement = lacksRequirement(formState)
  const exercisesQuery = useQuery({
    ...getCourseExercisesOptions({ path: { course_id: courseId } }),
    enabled: editing,
  })
  const exercises = exercisesQuery.data
  const moduleTotals = useMemo(
    () => (exercises ? totalsOf(exercises, chapterNumberById, starts, ends) : null),
    [exercises, chapterNumberById, starts, ends],
  )

  const onSubmitFormWrapper = (state: CourseModuleFormState): void => {
    setEditing(isCreate)
    onSubmitForm(module.id, formFieldsOf(state))
    onCancel?.()
  }

  const chapterOptions = chapters.map((chapter) => ({
    value: chapter.toString(),
    label: chapter.toString(),
  }))
  const hasConfigProblem = hasCreditRegistrationConfigProblem(creditRegistrationConfig)
  const courseCodeFoundInSisu =
    registersCredits(module) &&
    creditRegistrationConfig?.credit_registration_course_code_allowed === true
  const nameIsEditable = isCreate || module.name !== null

  const configCallout = (
    <CreditRegistrationConfigCallout
      configs={[
        { moduleName: module.name ?? t("default-module"), config: creditRegistrationConfig },
      ]}
    />
  )

  return (
    <FormProvider {...form}>
      <Card
        as="form"
        variant="compact"
        ref={formRef}
        aria-label={
          editing ? t("edit-module-named", { name: module.name ?? t("default-module") }) : undefined
        }
        onSubmit={handleSubmit(onSubmitFormWrapper)}
      >
        <Stack>
          <div className={headerCss}>
            <div className={headerTitleCss}>
              {editing && nameIsEditable ? (
                <TextField
                  name="name"
                  control={control}
                  label={isCreate ? t("name-of-module") : t("edit-module")}
                  rules={{ required: t("required-field") }}
                  isRequired
                />
              ) : (
                <span className={sectionHeadingCss}>
                  {module.name ? `${module.order_number}. ${module.name}` : t("default-module")}
                </span>
              )}
              {hasUnsavedChanges && <Badge tone={TONE.WARNING}>{t("badge-unsaved-changes")}</Badge>}
              {!editing && (
                <>
                  {registersCredits(module) && (
                    <Badge tone={TONE.INFO}>{t("badge-registers-to-study-registry")}</Badge>
                  )}
                  {hasConfigProblem && (
                    <Badge tone={TONE.WARNING}>
                      {t("badge-credit-registration-config-problem")}
                    </Badge>
                  )}
                  {sisuSetupProblems.length > 0 && (
                    <Badge tone={TONE.WARNING}>{t("badge-sisu-setup-problem")}</Badge>
                  )}
                </>
              )}
            </div>
            {!editing && (
              <div className={actionsCss}>
                <Button
                  ref={editButtonRef}
                  variant="secondary"
                  size="small"
                  type="button"
                  aria-label={t("edit-module-named", {
                    name: module.name ?? t("default-module"),
                  })}
                  onClick={() => {
                    setEditing(true)
                  }}
                >
                  {t("edit")}
                </Button>
                {onDeleteModule && module.name !== null && (
                  <Button
                    aria-label={t("button-text-delete")}
                    className={deleteButtonCss}
                    onClick={() => onDeleteModule(module.id)}
                    disabled={isSubmitting}
                    type="button"
                    variant="icon"
                    size="small"
                  >
                    <Trash size={16} />
                  </Button>
                )}
              </div>
            )}
          </div>

          {!editing && (
            <>
              <CollapsedSummary module={module} />
              {/* A course whose credits are failing has to say so without the editor being opened. */}
              {configCallout}
              <TeacherSisuSetupCallout
                problems={sisuSetupProblems}
                onEdit={() => setEditing(true)}
              />
              {children}
            </>
          )}

          {editing && (
            <>
              <fieldset className={groupCss}>
                <legend className={subheadingCss}>{t("heading-module-chapters")}</legend>
                <div className={fieldRowCss}>
                  <Select
                    name="starts"
                    control={control}
                    id={isCreate ? "new-module-start" : "editing-module-start"}
                    label={t("starts")}
                    options={chapterOptions}
                  />
                  <Select
                    name="ends"
                    control={control}
                    id={isCreate ? "new-module-ends" : "editing-module-ends"}
                    label={t("ends")}
                    options={chapterOptions}
                  />
                </div>
              </fieldset>

              <div>
                <ModuleCompletionFields
                  courseId={courseId}
                  chapterUnlockRule={
                    course.chapter_locking_enabled ? course.chapter_unlock_rule : null
                  }
                  isCourseDraft={course.is_draft}
                  savedUnlockPercentage={isCreate ? null : module.chapter_unlock_points_percentage}
                  linkedExams={linkedExams}
                  hasNoRequirement={hasNoRequirement}
                  moduleTotals={moduleTotals}
                  links={links}
                  canToggleCertificates={canToggleCertificates}
                />
                {configCallout}
                {courseCodeFoundInSisu && (
                  <p className={metaCss}>
                    {t("credit-registration-config-course-code-found", {
                      courseCode: module.uh_course_code,
                    })}
                  </p>
                )}
              </div>

              <div className={actionsCss}>
                <Button
                  variant="secondary"
                  size="medium"
                  type="button"
                  disabled={isSubmitting}
                  onClick={() => {
                    reset()
                    setEditing(false)
                    onCancel?.()
                  }}
                >
                  {t("button-text-cancel")}
                </Button>
                <Button
                  variant="primary"
                  size="medium"
                  disabled={!isValid || hasNoRequirement || isSubmitting}
                  type="submit"
                >
                  {isCreate ? t("create-module") : t("button-text-done")}
                </Button>
              </div>
            </>
          )}
        </Stack>
      </Card>
    </FormProvider>
  )
}

export default CourseModuleForm
