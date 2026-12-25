"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { useField } from "react-aria"

import { FieldError } from "./primitives/FieldError"
import {
  descriptionCss,
  errorCss,
  fieldRootCss,
  messagesCss,
  stackedLabelCss,
} from "./primitives/fieldShellStyles"
import {
  optionGroupCss,
  optionGroupLegendCss,
  optionGroupMessagesCss,
} from "./primitives/optionGroupStyles"

export interface CheckboxGroupProps {
  /** Names the group for everyone, and for a screen reader before its first checkbox. */
  label: React.ReactNode
  description?: React.ReactNode
  /** What is wrong with the choice as a whole. A checkbox shows its own error itself. */
  errorMessage?: React.ReactNode
  /** The `Checkbox`es, at any depth, and whatever is shown among them. */
  children: React.ReactNode
  className?: string
  "data-testid"?: string | undefined
}

/** What names the group is a `<legend>`. */
const NOT_A_LABEL = "span"

/** Wider than the gap above a checkbox's description, so that the description stays with its own. */
const listCss = css`
  display: grid;
  gap: var(--space-4);
`

/**
 * Checkboxes that belong under one label. Each `Checkbox` stays a form field of its own; for one
 * choice out of several, use `RadioGroup`, which this looks like.
 */
export const CheckboxGroup: React.FC<CheckboxGroupProps> = ({
  label,
  description,
  errorMessage,
  children,
  className,
  "data-testid": dataTestId,
}) => {
  const { labelProps, fieldProps, descriptionProps, errorMessageProps } = useField({
    label,
    labelElementType: NOT_A_LABEL,
    description,
    errorMessage,
    isInvalid: Boolean(errorMessage),
  })
  return (
    <fieldset
      {...fieldProps}
      className={cx(fieldRootCss, optionGroupCss, className)}
      data-testid={dataTestId}
    >
      <legend id={labelProps.id} className={cx(stackedLabelCss, optionGroupLegendCss)}>
        {label}
      </legend>
      <div className={listCss}>{children}</div>
      {(description || errorMessage) && (
        <div className={cx(messagesCss, optionGroupMessagesCss)}>
          {description && (
            <div {...descriptionProps} className={descriptionCss}>
              {description}
            </div>
          )}
          {errorMessage && (
            <FieldError {...errorMessageProps} className={errorCss}>
              {errorMessage}
            </FieldError>
          )}
        </div>
      )}
    </fieldset>
  )
}
