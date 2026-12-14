"use client"

import styled from "@emotion/styled"
import type { TFunction } from "i18next"
import React from "react"
import { useFormContext, useWatch } from "react-hook-form"
import { useTranslation } from "react-i18next"

import type { ExerciseNumbering } from "@/generated/api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { Radio, RadioGroup } from "@/shared-module/components"

import type { EditCourseFormValues } from "."

const FieldSet = styled.fieldset`
  margin-bottom: 1rem;
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-radius: 4px;
  padding: 0.5rem 1rem;
`

const Warning = styled.p`
  margin: 0.5rem 0 0;
  font-weight: 600;
  color: ${baseTheme.colors.gray[700]};
`

const EXERCISE_NUMBERINGS: ExerciseNumbering[] = ["per_chapter", "course_wide", "off"]

/** The label of an exercise numbering option in the course settings. */
export function exerciseNumberingLabel(mode: ExerciseNumbering, t: TFunction): string {
  const labels: Record<ExerciseNumbering, string> = {
    per_chapter: t("exercise-numbering-per-chapter"),
    course_wide: t("exercise-numbering-course-wide"),
    off: t("exercise-numbering-off"),
  }
  return labels[mode]
}

interface ExerciseNumberingFieldsProps {
  /** The saved mode, to warn before a change renumbers every exercise. */
  savedNumbering: ExerciseNumbering
}

/** The course settings' choice of how exercises are numbered in the course material. */
const ExerciseNumberingFields = ({
  savedNumbering,
}: ExerciseNumberingFieldsProps): React.ReactElement => {
  const { t } = useTranslation()
  const { control } = useFormContext<EditCourseFormValues>()
  // oxlint-disable-next-line i18next/no-literal-string
  const numbering = useWatch({ control, name: "exercise_numbering" })

  return (
    <FieldSet>
      <RadioGroup
        name="exercise_numbering"
        control={control}
        label={t("label-exercise-numbering")}
        description={t("exercise-numbering-help")}
      >
        {EXERCISE_NUMBERINGS.map((mode) => (
          <Radio key={mode} label={exerciseNumberingLabel(mode, t)} value={mode} />
        ))}
      </RadioGroup>
      {numbering !== savedNumbering && (
        <Warning role="status">{t("exercise-numbering-change-warning")}</Warning>
      )}
    </FieldSet>
  )
}

export default ExerciseNumberingFields
