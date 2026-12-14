"use client"

import { css } from "@emotion/css"
import styled from "@emotion/styled"
import React, { useRef } from "react"
import { useFieldArray, useFormContext } from "react-hook-form"
import { useTranslation } from "react-i18next"
import { v4 } from "uuid"

import type { EditCourseAudience, EditCoursePrerequisite } from "@/generated/api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { nullIfEmptyString } from "@/shared-module/common/utils/strings"
import { Button, nullIfEmpty, TextField } from "@/shared-module/components"

const FieldSet = styled.fieldset`
  display: flex;
  flex-flow: column;
  margin-bottom: 1rem;
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-radius: 4px;
  padding: 1rem;
  gap: 1rem;
`

const Legend = styled.legend`
  font-weight: 600;
  padding: 0 0.25rem;
`

const rowStyles = css`
  display: flex;
  flex-flow: row wrap;
  align-items: normal;
  justify-content: space-between;
  gap: 1rem;
`

/** Form values the fields edit; the surrounding form must provide them through `FormProvider`. */
export interface AudienceAndPrerequisiteValues {
  prerequisites: EditCoursePrerequisite[]
  audiences: EditCourseAudience[]
}

interface Props {
  courseId: string
}

const takeRemovedId = (removedIds: string[], currentIds: string[]) =>
  removedIds.find((id) => !currentIds.includes(id)) ?? v4()

const AudienceAndPrerequisiteFields: React.FC<Props> = ({ courseId }) => {
  const { t } = useTranslation()
  const { control, getValues } = useFormContext<AudienceAndPrerequisiteValues>()

  const prerequisiteArray = useFieldArray({ control, name: "prerequisites" })
  const audienceArray = useFieldArray({ control, name: "audiences" })

  // Re-adding with a removed row's id keeps that row's stored embedding when the text is unchanged.
  const removedPrerequisiteIds = useRef<string[]>([])
  const removedAudienceIds = useRef<string[]>([])

  const removePrerequisite = (index: number) => {
    removedPrerequisiteIds.current.push(getValues(`prerequisites.${index}.id`))
    prerequisiteArray.remove(index)
  }

  const addPrerequisite = () => {
    prerequisiteArray.append({
      id: takeRemovedId(
        removedPrerequisiteIds.current,
        getValues("prerequisites").map((row) => row.id),
      ),
      course_id: courseId,
      prerequisite: "",
    })
  }

  const removeAudience = (index: number) => {
    removedAudienceIds.current.push(getValues(`audiences.${index}.id`))
    audienceArray.remove(index)
  }

  const addAudience = () => {
    audienceArray.append({
      id: takeRemovedId(
        removedAudienceIds.current,
        getValues("audiences").map((row) => row.id),
      ),
      course_id: courseId,
      audience: "",
    })
  }

  return (
    <>
      <TextListFieldSet
        legend={t("prerequisites-fieldset-title")}
        rowIds={prerequisiteArray.fields.map((field) => field.id)}
        fieldLabel={(index) => t("text-field-label-prerequisites", { index: index + 1 })}
        fieldName={(index) => `prerequisites.${index}.prerequisite` as const}
        onRemove={removePrerequisite}
        addLabel={t("add-new-prerequisite")}
        onAdd={addPrerequisite}
      />
      <TextListFieldSet
        legend={t("audiences-fieldset-title")}
        rowIds={audienceArray.fields.map((field) => field.id)}
        fieldLabel={(index) => t("text-field-label-audiences", { index: index + 1 })}
        fieldName={(index) => `audiences.${index}.audience` as const}
        onRemove={removeAudience}
        addLabel={t("add-new-audience")}
        onAdd={addAudience}
      />
    </>
  )
}

interface TextListFieldSetProps {
  legend: string
  rowIds: string[]
  fieldLabel: (index: number) => string
  fieldName: (
    index: number,
  ) => `prerequisites.${number}.prerequisite` | `audiences.${number}.audience`
  onRemove: (index: number) => void
  addLabel: string
  onAdd: () => void
}

const TextListFieldSet: React.FC<TextListFieldSetProps> = ({
  legend,
  rowIds,
  fieldLabel,
  fieldName,
  onRemove,
  addLabel,
  onAdd,
}) => {
  const { t } = useTranslation()
  const { control } = useFormContext<AudienceAndPrerequisiteValues>()
  const nonEmptyRules = {
    ...nullIfEmpty,
    validate: (value: string) => (nullIfEmptyString(value) ? true : t("field-cannot-be-empty")),
  }
  return (
    <FieldSet>
      <Legend>{legend}</Legend>
      {rowIds.map((rowId, index) => (
        <div key={rowId} className={rowStyles}>
          <div
            className={css`
              flex: 1 1 400px;
            `}
          >
            <TextField
              control={control}
              label={fieldLabel(index)}
              name={fieldName(index)}
              rules={nonEmptyRules}
            />
          </div>
          <Button
            className={css`
              height: fit-content;
              padding: 0.5rem;
            `}
            size="small"
            type="button"
            variant="tertiary"
            onClick={() => onRemove(index)}
          >
            {t("button-remove")}
          </Button>
        </div>
      ))}
      <div>
        <Button size="medium" type="button" variant="secondary" onClick={onAdd}>
          {addLabel}
        </Button>
      </div>
    </FieldSet>
  )
}

export default AudienceAndPrerequisiteFields
