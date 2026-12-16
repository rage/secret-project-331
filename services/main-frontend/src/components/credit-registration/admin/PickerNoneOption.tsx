"use client"

import { css } from "@emotion/css"
import React from "react"

import { RADIO_LABEL_INSET, Radio } from "@/shared-module/components"

import { CONTROL_COLUMN_INSET } from "./lookIntoStyles"

const optionCss = css`
  padding-top: var(--space-3);
  padding-inline-start: ${CONTROL_COLUMN_INSET};
`

const nestedCss = css`
  margin-inline-start: ${RADIO_LABEL_INSET};
  padding-top: var(--space-3-5);
`

/**
 * The "none of these" choice under a single-pick table, lined up with the table's radio column.
 * Picking it is the caller's cue to clear the table's pick; `children` show while it is picked.
 */
const PickerNoneOption: React.FC<{
  name: string
  label: string
  /** Says what comes next, and that picking this clears the pick in the table above. */
  description: React.ReactNode
  isPicked: boolean
  onPick: () => void
  children?: React.ReactNode
}> = ({ name, label, description, isPicked, onPick, children }) => (
  <div className={optionCss}>
    <Radio
      name={name}
      value={name}
      checked={isPicked}
      onChange={onPick}
      label={label}
      description={description}
    />
    {isPicked && children && <div className={nestedCss}>{children}</div>}
  </div>
)

export default PickerNoneOption
