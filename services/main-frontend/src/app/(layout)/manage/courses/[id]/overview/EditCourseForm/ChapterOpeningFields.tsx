"use client"

import styled from "@emotion/styled"
import React from "react"
import { useFormContext } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { baseTheme } from "@/shared-module/common/styles"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { Radio, RadioGroup } from "@/shared-module/components"

import type { ChapterOpening, EditCourseFormValues } from "."

const FieldSet = styled.fieldset`
  margin-bottom: 1rem;
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-radius: 4px;
  padding: 0.5rem 1rem;
`

const CHAPTER_OPENINGS: ChapterOpening[] = ["all_open", "lock_previous", "points_in_previous"]

/** The course settings' choice of how chapters open for students. */
const ChapterOpeningFields = (): React.ReactElement => {
  const { t } = useTranslation()
  const { control } = useFormContext<EditCourseFormValues>()

  const labels: Record<ChapterOpening, string> = {
    all_open: t("chapter-opening-all-open"),
    lock_previous: t("chapter-opening-lock-previous"),
    points_in_previous: t("chapter-opening-points-in-previous"),
  }
  const descriptions: Record<ChapterOpening, string> = {
    all_open: "",
    lock_previous: t("chapter-opening-lock-previous-description"),
    points_in_previous: t("chapter-opening-points-in-previous-description"),
  }

  return (
    <FieldSet>
      <RadioGroup name="chapter_opening" control={control} label={t("label-chapter-opening")}>
        {CHAPTER_OPENINGS.map((opening) => (
          <Radio
            key={opening}
            label={labels[opening]}
            value={opening}
            {...includeIf(descriptions[opening], { description: descriptions[opening] })}
          />
        ))}
      </RadioGroup>
    </FieldSet>
  )
}

export default ChapterOpeningFields
