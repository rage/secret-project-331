"use client"

import { css } from "@emotion/css"
import React, { useEffect, useMemo } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type {
  PickedLtiItem,
  PickerCourse,
  PickerCourseContent,
  PickerGroup,
  PickerGroupKind,
  PickerItem,
} from "@/generated/api/types.generated"
import useLanguageName from "@/shared-module/common/hooks/useLanguageName"
import { dateToString } from "@/shared-module/common/utils/time"
import { Button, EmptyState, LoadingRegion, Notice, Select } from "@/shared-module/components"

import { CourseChoices } from "./CourseChoices"
import { courseTree, targetsIn } from "./courseTree"
import { Choice, ChoiceGroup, type PickerFields } from "./PickerChoice"

const GROUP_LABELS = {
  exam: "picker-group-exams",
} as const satisfies Record<PickerGroupKind, string>

const formCss = css`
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
`

const noticeCss = css`
  margin-bottom: var(--space-6);
`

const actionsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
`

const lineCss = css`
  display: block;
`

export interface OpenCourse {
  courseId: string
  content: PickerCourseContent
}

interface PickerFormProps {
  platformName: string
  acceptsMultiple: boolean
  maxItems: number
  groups: PickerGroup[]
  courses: PickerCourse[]
  /** The version whose content is shown. */
  openCourse: OpenCourse | null
  isOpeningCourse: boolean
  isSubmitting: boolean
  onOpenCourse: (courseId: string) => void
  /** Gets no items when the teacher cancels. */
  onPick: (items: PickedLtiItem[]) => void
}

/** The form where a teacher chooses what to add to the platform. */
export const PickerForm: React.FC<PickerFormProps> = ({
  platformName,
  acceptsMultiple,
  maxItems,
  groups,
  courses,
  openCourse,
  isOpeningCourse,
  isSubmitting,
  onOpenCourse,
  onPick,
}) => {
  const { t } = useTranslation(LTI_NS)
  const languageName = useLanguageName()
  const { control, handleSubmit, setError, clearErrors, setValue, watch, formState } =
    useForm<PickerFields>({ defaultValues: { checked: {}, single: "", courseId: "" } })
  const exams = groups.flatMap((group) => group.items)
  const [courseId, checked, single] = watch(["courseId", "checked", "single"])
  // Opening a course spends the code, so nothing else may be sent meanwhile.
  const isBusy = isSubmitting || isOpeningCourse

  useEffect(() => {
    if (courseId !== "") {
      onOpenCourse(courseId)
    }
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [courseId])

  const course = useMemo(() => {
    for (const { target, versions } of courses) {
      const version = versions.find(({ course_id }) => course_id === openCourse?.courseId)
      if (version && openCourse) {
        const { content } = openCourse
        return { title: version.title, content, tree: courseTree(target, content) }
      }
    }
    return null
  }, [courses, openCourse])

  // Only these are added: a choice in a course that is no longer open does not count.
  const shown: PickedLtiItem[] = [
    // The form says that adding an unpublished exam publishes it.
    ...exams.map(({ target, is_published }) => ({ target, may_publish: !is_published })),
    ...(course ? targetsIn([course.tree]) : []).map((target) => ({
      target,
      may_publish: false,
      course_id: openCourse?.courseId ?? null,
    })),
  ]
  const chosen = acceptsMultiple
    ? Object.keys(checked).filter((target) => checked[target] === true)
    : [single].filter((target) => target !== "")
  const hasChoiceElsewhere = chosen.some((target) => !shown.some((item) => item.target === target))

  const submit = handleSubmit((fields) => {
    const picked = shown.filter(({ target }) =>
      acceptsMultiple ? fields.checked[target] === true : fields.single === target,
    )
    if (picked.length === 0) {
      setError("root", { message: t("picker-select-one") })
      return
    }
    if (picked.length > maxItems) {
      setError("root", {
        message: t("picker-too-many", { max: maxItems, number: picked.length }),
      })
      return
    }
    onPick(picked)
  })

  const describe = (item: PickerItem) =>
    (item.starts_at || !item.is_published) && (
      <>
        {item.starts_at && (
          <span className={lineCss}>
            {t("picker-starts-at", { time: dateToString(item.starts_at) })}
          </span>
        )}
        {!item.is_published && (
          <span className={lineCss}>{t("picker-not-published", { platform: platformName })}</span>
        )}
      </>
    )

  const cancelButton = (
    <Button
      type="button"
      variant="secondary"
      size="medium"
      disabled={isBusy}
      onPress={() => onPick([])}
    >
      {t("picker-cancel")}
    </Button>
  )

  if (exams.length === 0 && courses.length === 0) {
    return (
      <EmptyState
        title={t("picker-empty-title")}
        hint={t("picker-empty-hint")}
        action={cancelButton}
      />
    )
  }

  return (
    <form
      className={formCss}
      onSubmit={(event) => {
        clearErrors("root")
        void submit(event)
      }}
    >
      {courses.length > 0 && (
        <Select
          name="courseId"
          control={control}
          label={t("picker-course")}
          description={t("picker-course-hint", { platform: platformName })}
          placeholder={t("picker-course-placeholder")}
          isDisabled={isBusy}
          options={courses.map(({ title, versions }) => {
            const options = versions.map((version) => ({
              value: version.course_id,
              label:
                versions.length > 1
                  ? t("picker-course-version", {
                      course: version.title,
                      language: languageName(version.language_code),
                    })
                  : version.title,
            }))
            return options.length === 1 && options[0] ? options[0] : { label: title, options }
          })}
        />
      )}
      {isOpeningCourse && <LoadingRegion label={t("picker-course-opening")} />}
      {course && !isOpeningCourse && (
        <CourseChoices
          key={openCourse?.courseId}
          control={control}
          acceptsMultiple={acceptsMultiple}
          {...course}
          isPicked={(target) => checked[target] === true}
          onPickAll={(targets) => targets.forEach((target) => setValue(`checked.${target}`, true))}
        />
      )}
      {exams.some((exam) => !exam.is_published) && (
        <Notice tone="warning" title={t("picker-publishes-exams-title")}>
          {t("picker-publishes-exams-body", { platform: platformName })}
        </Notice>
      )}
      {groups
        .filter((group) => group.items.length > 0)
        .map((group) => (
          <ChoiceGroup
            key={group.kind}
            control={control}
            acceptsMultiple={acceptsMultiple}
            label={t(GROUP_LABELS[group.kind])}
          >
            {group.items.map((item) => (
              <Choice
                key={item.target}
                control={control}
                acceptsMultiple={acceptsMultiple}
                target={item.target}
                label={item.title}
                description={describe(item)}
              />
            ))}
          </ChoiceGroup>
        ))}
      {formState.errors.root && (
        <div role="alert">
          <Notice tone="danger" title={formState.errors.root.message} />
        </div>
      )}
      <div>
        <div role="status">
          {hasChoiceElsewhere && (
            <Notice tone="warning" title={t("picker-elsewhere-title")} className={noticeCss}>
              {t("picker-elsewhere-body")}
            </Notice>
          )}
        </div>
        <div className={actionsCss}>
          <Button
            type="submit"
            variant="primary"
            size="medium"
            disabled={isOpeningCourse}
            isLoading={isSubmitting}
          >
            {t("picker-add")}
          </Button>
          {cancelButton}
        </div>
      </div>
    </form>
  )
}
