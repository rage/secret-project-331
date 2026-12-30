"use client"

import { css, cx } from "@emotion/css"
import React, { useId } from "react"
import { mergeProps, useFocusRing, useObjectRef, useRadio } from "react-aria"

import { joinAriaDescribedBy } from "../../lib/utils/field"
import { atLeast } from "../../styles/breakpoints"
import { resolveButtonRootCss } from "../primitives/buttonStyles"
import {
  checkableBadgeCss,
  checkableContentCss,
  checkableInputCss,
  checkableLabelCss,
  checkableRowCss,
  choiceMarkCss,
  choiceMarkVisibleCss,
  radioMarkCss,
  resolveCheckableSizeCss,
  resolveChoiceIndicatorCss,
} from "../primitives/checkableStyles"
import { CheckIcon } from "../primitives/CheckIcon"
import { FieldError } from "../primitives/FieldError"
import { descriptionCss, errorCss } from "../primitives/fieldShellStyles"
import { radioListRevealCss } from "../RadioGroup"
import { Reveal } from "../Reveal"
import type { RadioContextValue, RadioInnerProps } from "./radioTypes"

// oxlint-disable-next-line i18next/no-literal-string
const defaultFieldSize = "md" as const

/**
 * The focus ring the button styles draw on `:focus-visible`, moved onto the label: the focus is on
 * the input the label covers, so the label itself never matches that selector.
 */
const segmentedOptionCss = css`
  /* The button sizes fix a height, which a description under the label would overflow. */
  height: auto;
  min-height: var(--control-height-md);
  padding-block: var(--space-2);

  &[data-focus-visible="true"] {
    box-shadow:
      0 0 0 var(--focus-ring-offset) var(--focus-ring-offset-color),
      0 0 0 calc(var(--focus-ring-offset) + var(--focus-ring-width)) var(--focus-ring-color);
  }
`

const segmentedContentCss = css`
  display: grid;
  gap: var(--space-1);
  white-space: normal;
`

/** `RadioGroup`'s `fillWidth`: splits the row evenly instead of each option hugging its own text. */
const segmentedFillWidthCss = css`
  flex: 1 1 15rem;
  justify-content: center;
  text-align: center;
`

const segmentedCheckedLabelCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
`

/** How far a radio's label sits from the row's start: the 20px indicator plus the gap. */
export const RADIO_LABEL_INSET = "calc(20px + var(--space-3))"

/** Lines `nestedContent` up with the label text. */
const nestedContentCss = css`
  margin-inline-start: var(--space-3-5);
  padding-top: var(--space-3-5);
  padding-bottom: var(--space-2);

  ${atLeast("sm")} {
    margin-inline-start: ${RADIO_LABEL_INSET};
  }
`

const nestedContentRuleCss = css`
  padding: var(--space-2) 0 var(--space-2) var(--space-3-5);
  border-inline-start: 2px solid var(--color-green-600);

  ${atLeast("sm")} {
    padding-inline-start: var(--space-4);
  }
`

/** The option's own description and error, which both variants hang under the label. */
const RadioNotes: React.FC<{
  description: React.ReactNode
  descriptionId: string
  errorMessage: React.ReactNode
  errorMessageId: string
}> = ({ description, descriptionId, errorMessage, errorMessageId }) => (
  <>
    {description ? (
      <span className={descriptionCss} id={descriptionId}>
        {description}
      </span>
    ) : null}
    {errorMessage ? (
      <FieldError inline className={errorCss} id={errorMessageId}>
        {errorMessage}
      </FieldError>
    ) : null}
  </>
)

/** Renders a radio option when nested inside `RadioGroup`. */
export function RadioInGroup({
  forwardedRef,
  group,
  ...props
}: RadioInnerProps & { group: RadioContextValue }) {
  const {
    label,
    badge,
    description,
    errorMessage,
    fieldSize,
    isDisabled,
    className,
    value,
    disabled,
    checked: _checked,
    defaultChecked: _defaultChecked,
    "aria-describedby": ariaDescribedBy,
    onChange,
    required: _required,
    nestedContent,
    nestedContentVariant = "rule",
    isHidden,
    ...rest
  } = props

  const inputRef = useObjectRef(forwardedRef)
  const { focusProps, isFocusVisible } = useFocusRing()
  const descriptionId = useId()
  const errorMessageId = useId()
  const resolvedFieldSize = fieldSize ?? group.fieldSize ?? defaultFieldSize
  const radioValue = value === undefined ? undefined : String(value)
  const {
    inputProps,
    isDisabled: isRadioDisabled,
    isSelected,
    labelProps,
  } = useRadio(
    {
      children: label,
      value: radioValue as string,
      isDisabled: Boolean(isDisabled || disabled),
    },
    group.state,
    inputRef,
  )

  // The group's own description is wired to the radiogroup; react-aria's copy on every radio is dropped.
  const describedBy = joinAriaDescribedBy(
    ariaDescribedBy,
    description ? descriptionId : undefined,
    errorMessage ? errorMessageId : undefined,
  )
  const { type: _ignoredType, ...inputDomProps } = rest as typeof rest & { type?: string }

  const mergedInputProps = mergeProps(inputProps, focusProps, {
    ...inputDomProps,
    onChange,
    type: "radio" as const,
  })

  if (group.variant === "segmented") {
    return (
      <label
        {...labelProps}
        className={cx(
          resolveButtonRootCss({
            size: "medium",
            variant: isSelected ? "primary" : "secondary",
          }),
          segmentedOptionCss,
          group.fillWidth && segmentedFillWidthCss,
          className,
        )}
        data-disabled={String(isRadioDisabled)}
        data-focus-visible={String(isFocusVisible)}
        data-selected={String(isSelected)}
      >
        <input
          {...mergedInputProps}
          ref={inputRef}
          className={checkableInputCss}
          aria-describedby={describedBy}
        />
        <span className={segmentedContentCss}>
          {group.showCheckMark && isSelected ? (
            <span className={segmentedCheckedLabelCss}>
              <CheckIcon />
              {label}
            </span>
          ) : (
            <span>{label}</span>
          )}
          <RadioNotes
            description={description}
            descriptionId={descriptionId}
            errorMessage={errorMessage}
            errorMessageId={errorMessageId}
          />
        </span>
      </label>
    )
  }

  const option = (
    <label
      {...labelProps}
      className={cx(checkableRowCss, resolveCheckableSizeCss(resolvedFieldSize), className)}
      data-disabled={String(isRadioDisabled)}
    >
      <input
        {...mergedInputProps}
        ref={inputRef}
        className={checkableInputCss}
        aria-describedby={describedBy}
      />
      <span
        className={resolveChoiceIndicatorCss(resolvedFieldSize, "radio")}
        aria-hidden="true"
        data-disabled={String(isRadioDisabled)}
        data-focus-visible={String(isFocusVisible)}
        data-invalid={String(group.state.isInvalid)}
        data-selected={String(isSelected)}
      >
        {isSelected ? (
          <span className={cx(choiceMarkCss, choiceMarkVisibleCss, radioMarkCss)} />
        ) : null}
      </span>
      <span className={checkableContentCss}>
        <span className={checkableLabelCss}>
          {label}
          {badge ? <span className={checkableBadgeCss}>{badge}</span> : null}
        </span>
        <RadioNotes
          description={description}
          descriptionId={descriptionId}
          errorMessage={errorMessage}
          errorMessageId={errorMessageId}
        />
      </span>
    </label>
  )

  const optionWithNestedContent =
    nestedContent === undefined || nestedContent === null ? (
      option
    ) : (
      <div>
        {option}
        <Reveal isOpen={isSelected} className={nestedContentCss}>
          <div className={nestedContentVariant === "rule" ? nestedContentRuleCss : undefined}>
            {nestedContent}
          </div>
        </Reveal>
      </div>
    )

  if (isHidden === undefined) {
    return optionWithNestedContent
  }

  return (
    <Reveal isOpen={!isHidden} rootClassName={radioListRevealCss}>
      {optionWithNestedContent}
    </Reveal>
  )
}
