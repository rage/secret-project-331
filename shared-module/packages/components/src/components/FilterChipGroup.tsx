"use client"

import { css, cx } from "@emotion/css"
import { useRadioGroupState } from "@react-stately/radio"
import type { RadioGroupState } from "@react-stately/radio"
import { useToggleState } from "@react-stately/toggle"
import React from "react"
import {
  mergeProps,
  useFocusRing,
  useRadio,
  useRadioGroup,
  useToggleButton,
  VisuallyHidden,
} from "react-aria"

export interface FilterChipOption {
  /** Stable value reported to `onChange`. */
  id: string
  /** The visible name. */
  label: string
  /** How many rows the option selects, over the whole collection rather than the current page. */
  count?: number
}

type FilterChipGroupSelection =
  | {
      /** `single` is a radio group: exactly one option applies at a time. */
      selectionMode: "single"
      /** Id of the selected option. */
      value: string
      onChange: (value: string) => void
    }
  | {
      /** `multiple` is a row of toggle buttons that combine. */
      selectionMode: "multiple"
      /** Ids of the selected options. */
      value: ReadonlySet<string>
      onChange: (value: Set<string>) => void
    }

export type FilterChipGroupProps = FilterChipGroupSelection & {
  /** Names the group for assistive tech, e.g. "Check status". Not shown. */
  label: string
  options: readonly FilterChipOption[]
  className?: string
  "data-testid"?: string | undefined
}

export interface FilterChipProps {
  /** The visible name. */
  label: string
  /** How many rows the chip selects. */
  count?: number | undefined
  isSelected: boolean
  onChange: (isSelected: boolean) => void
  className?: string
  "data-testid"?: string | undefined
}

const HORIZONTAL = "horizontal"
const GROUP_ROLE = "group"

const groupCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
`

const chipCss = css`
  display: inline-flex;
  align-items: baseline;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-3-5);
  border: 1px solid var(--filter-chip-border);
  border-radius: var(--radius-full);
  background: var(--filter-chip-surface);
  color: var(--filter-chip-fg);
  font: inherit;
  font-size: var(--font-size-1);
  font-weight: 500;
  line-height: 1.2;
  cursor: pointer;
  outline: none;

  &:hover {
    border-color: var(--filter-chip-border-hover);
  }

  &[data-focus-visible="true"] {
    outline: var(--focus-ring-width) solid var(--filter-chip-focus-ring);
    outline-offset: var(--focus-ring-offset);
  }

  /* Three cues at once, because a row of chips is read by scanning: fill, border weight and
     type weight. */
  &[data-selected="true"] {
    border-color: var(--filter-chip-selected-border);
    box-shadow: inset 0 0 0 1px var(--filter-chip-selected-border);
    background: var(--filter-chip-selected-surface);
    color: var(--filter-chip-selected-fg);
    font-weight: 700;
  }
`

const countCss = css`
  color: var(--filter-chip-count-fg);
  font-variant-numeric: tabular-nums;
  font-weight: 500;

  [data-selected="true"] > & {
    color: var(--filter-chip-selected-fg);
  }
`

const ChipContent: React.FC<{ label: string; count: number | undefined }> = ({ label, count }) => (
  <>
    <span>{label}</span>
    {count !== undefined ? <span className={countCss}>{count}</span> : null}
  </>
)

/**
 * One toggle chip on its own, e.g. "Filter to these modules" beside a banner. For a set of
 * options use `FilterChipGroup`.
 *
 * @example
 * <FilterChip label="Filter to these modules" count={3} isSelected={on} onChange={setOn} />
 */
export const FilterChip: React.FC<FilterChipProps> = ({
  label,
  count,
  isSelected,
  onChange,
  className,
  "data-testid": dataTestId,
}) => {
  const ref = React.useRef<HTMLButtonElement>(null)
  const state = useToggleState({ isSelected, onChange })
  const { buttonProps } = useToggleButton({}, state, ref)
  const { focusProps, isFocusVisible } = useFocusRing()
  return (
    <button
      {...mergeProps(buttonProps, focusProps)}
      ref={ref}
      type="button"
      className={cx(chipCss, className)}
      data-selected={state.isSelected}
      data-focus-visible={isFocusVisible}
      data-testid={dataTestId}
    >
      <ChipContent label={label} count={count} />
    </button>
  )
}

const RadioChip: React.FC<{ option: FilterChipOption; state: RadioGroupState }> = ({
  option,
  state,
}) => {
  const ref = React.useRef<HTMLInputElement>(null)
  const { inputProps, isSelected } = useRadio({ value: option.id }, state, ref)
  const { focusProps, isFocusVisible } = useFocusRing()
  return (
    <label className={chipCss} data-selected={isSelected} data-focus-visible={isFocusVisible}>
      <VisuallyHidden>
        <input {...mergeProps(inputProps, focusProps)} ref={ref} />
      </VisuallyHidden>
      <ChipContent label={option.label} count={option.count} />
    </label>
  )
}

const SingleSelectGroup: React.FC<Extract<FilterChipGroupProps, { selectionMode: "single" }>> = ({
  label,
  options,
  value,
  onChange,
  className,
  "data-testid": dataTestId,
}) => {
  const state = useRadioGroupState({ value, onChange, orientation: HORIZONTAL })
  const { radioGroupProps } = useRadioGroup({ "aria-label": label, orientation: HORIZONTAL }, state)
  return (
    <div {...radioGroupProps} className={cx(groupCss, className)} data-testid={dataTestId}>
      {options.map((option) => (
        <RadioChip key={option.id} option={option} state={state} />
      ))}
    </div>
  )
}

const MultipleSelectGroup: React.FC<
  Extract<FilterChipGroupProps, { selectionMode: "multiple" }>
> = ({ label, options, value, onChange, className, "data-testid": dataTestId }) => (
  <div
    role={GROUP_ROLE}
    aria-label={label}
    className={cx(groupCss, className)}
    data-testid={dataTestId}
  >
    {options.map((option) => (
      <FilterChip
        key={option.id}
        label={option.label}
        count={option.count}
        isSelected={value.has(option.id)}
        onChange={(isSelected) => {
          const next = new Set(value)
          if (isSelected) {
            next.add(option.id)
          } else {
            next.delete(option.id)
          }
          onChange(next)
        }}
      />
    ))}
  </div>
)

/**
 * A row of chips that filters a list, each with an optional count. Single selection is a radio
 * group (arrow keys move between chips); multiple selection is a group of toggle buttons.
 *
 * @example
 * <FilterChipGroup
 *   label="Check status"
 *   selectionMode="single"
 *   value={filter}
 *   onChange={setFilter}
 *   options={[{ id: "open", label: "Open", count: 2 }, { id: "all", label: "All", count: 32 }]}
 * />
 */
export const FilterChipGroup: React.FC<FilterChipGroupProps> = (props) =>
  props.selectionMode === "single" ? (
    <SingleSelectGroup {...props} />
  ) : (
    <MultipleSelectGroup {...props} />
  )
