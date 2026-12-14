"use client"

import { css } from "@emotion/css"
import React, { useId, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { useToggleFocus } from "../lib/hooks/useToggleFocus"
import { Button } from "./Button"
import { Card, type CardHeadingLevel } from "./Card"
import { ErrorNotice } from "./ErrorNotice"
import { Row } from "./layout/Row"
import { showToast, TOAST_TONE } from "./toast/toastQueue"

export interface EditableSectionProps {
  title: React.ReactNode
  /** Defaults to 2. */
  headingLevel?: CardHeadingLevel
  /** The saved values, shown until Edit is pressed. */
  children: React.ReactNode
  /** The fields, rendered inside the section's `form` while editing. */
  form: React.ReactNode
  /**
   * Saves the form when it is submitted. Resolve `true` once saved: the section shows the
   * "Saved" toast, returns to the saved values and focuses Edit. Resolve `false` when nothing
   * was saved and the fields already say why, as after failed validation. A rejection is shown
   * above the buttons and the section stays in edit mode.
   */
  onSave: () => Promise<boolean>
  /** Called when editing is cancelled. Reset the fields to the saved values here. */
  onCancel?: () => void
  /**
   * Called when editing starts, to focus a field. By default the first input, select or textarea
   * of the form takes focus.
   */
  focusFirstField?: () => void
  /** Replaces "Edit" when the title alone does not tell a page's Edit buttons apart. */
  editLabel?: string
  editIcon?: React.ReactNode
  /** Replaces "Saved" in the toast. */
  savedMessage?: string
  className?: string
  "data-testid"?: string | undefined
  /** Lands on the Edit button. */
  "data-testid-edit"?: string | undefined
}

const formCss = css`
  display: grid;
  gap: var(--card-gap);
  max-width: var(--layout-form-max-width);
`

const FIRST_FIELD_SELECTOR = "input:not([type='hidden']), select, textarea"

/**
 * A card that shows saved values and, after Edit, the form that changes them. Save and Cancel
 * return to the saved values and move focus back to Edit; a failed save is shown in the form.
 * The fields and the saving are the caller's.
 */
export const EditableSection: React.FC<EditableSectionProps> = ({
  title,
  headingLevel = 2,
  children,
  form,
  onSave,
  onCancel,
  focusFirstField,
  editLabel,
  editIcon,
  savedMessage,
  className,
  "data-testid": dataTestId,
  "data-testid-edit": editTestId,
}) => {
  const { t } = useTranslation("shared-module")
  const [isEditing, setIsEditing] = useState(false)
  const [isSaving, setIsSaving] = useState(false)
  const [saveError, setSaveError] = useState<unknown>(null)
  const formRef = useRef<HTMLFormElement>(null)
  const headingId = useId()
  const editButtonId = useId()

  const editButtonRef = useToggleFocus(isEditing, () => {
    if (focusFirstField) {
      focusFirstField()
    } else {
      formRef.current?.querySelector<HTMLElement>(FIRST_FIELD_SELECTOR)?.focus()
    }
  })

  const handleSubmit = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (isSaving) {
      return
    }
    setIsSaving(true)
    setSaveError(null)
    try {
      if (await onSave()) {
        setIsEditing(false)
        showToast({ tone: TOAST_TONE.SUCCESS, title: savedMessage ?? t("editable-section.saved") })
      }
    } catch (error) {
      setSaveError(error)
    } finally {
      setIsSaving(false)
    }
  }

  const handleCancel = () => {
    onCancel?.()
    setSaveError(null)
    setIsEditing(false)
  }

  return (
    <Card
      title={title}
      headingLevel={headingLevel}
      headingId={headingId}
      className={className}
      data-testid={dataTestId}
      actions={
        isEditing ? undefined : (
          <Button
            ref={editButtonRef}
            variant="tertiary"
            size="small"
            icon={editIcon}
            onPress={() => setIsEditing(true)}
            data-testid={editTestId}
            // "Edit" alone is the same on every section of a page; the title tells them apart.
            {...(editLabel === undefined
              ? {
                  domProps: { id: editButtonId },
                  "aria-labelledby": `${editButtonId} ${headingId}`,
                }
              : {})}
          >
            {editLabel ?? t("editable-section.edit")}
          </Button>
        )
      }
    >
      {isEditing ? (
        <form
          ref={formRef}
          noValidate
          aria-labelledby={headingId}
          className={formCss}
          onSubmit={(event) => void handleSubmit(event)}
        >
          {form}
          {saveError !== null && (
            // oxlint-disable-next-line i18next/no-literal-string
            <ErrorNotice error={saveError} density="compact" headingLevel={3} />
          )}
          <Row justify="end" gap="sm">
            <Button variant="secondary" type="button" onPress={handleCancel} disabled={isSaving}>
              {t("editable-section.cancel")}
            </Button>
            <Button variant="primary" type="submit" isLoading={isSaving}>
              {t("editable-section.save")}
            </Button>
          </Row>
        </form>
      ) : (
        children
      )}
    </Card>
  )
}
