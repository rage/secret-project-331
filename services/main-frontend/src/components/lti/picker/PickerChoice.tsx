"use client"

import React from "react"
import type { Control } from "react-hook-form"

import { Checkbox, CheckboxGroup, Radio, RadioGroup } from "@/shared-module/components"

export interface PickerFields {
  /** By target. Used when the platform takes many items. */
  checked: Record<string, boolean>
  /** A target. Used when the platform takes one item. */
  single: string
  /** The language version whose content is shown. */
  courseId: string
}

export interface PickerMode {
  control: Control<PickerFields>
  acceptsMultiple: boolean
}

interface ChoiceGroupProps extends PickerMode {
  label: string
  children: React.ReactNode
}

/** Holds the `Choice`s that belong under one label, at any depth. */
export const ChoiceGroup: React.FC<ChoiceGroupProps> = ({
  control,
  acceptsMultiple,
  label,
  children,
}) =>
  acceptsMultiple ? (
    <CheckboxGroup label={label}>{children}</CheckboxGroup>
  ) : (
    <RadioGroup name="single" control={control} label={label}>
      {children}
    </RadioGroup>
  )

interface ChoiceProps extends PickerMode {
  target: string
  label: string
  description?: React.ReactNode
}

export const Choice: React.FC<ChoiceProps> = ({
  control,
  acceptsMultiple,
  target,
  label,
  description,
}) =>
  acceptsMultiple ? (
    <Checkbox
      name={`checked.${target}`}
      control={control}
      label={label}
      description={description}
    />
  ) : (
    <Radio value={target} label={label} description={description} />
  )
