"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { omitUndefined } from "../lib/utils/nullability"
import { CopyButton } from "./CopyButton"

export interface CopyableTextProps {
  /** Shown in full and copied as it is. */
  value: string
  /** Accessible name and tooltip of the button, e.g. "Copy login URL". Defaults to "Copy". */
  copyLabel?: string
  className?: string
}

const rootCss = css`
  display: inline-flex;
  gap: var(--space-2);
  align-items: center;
  max-width: 100%;
`

const valueCss = css`
  min-width: 0;
  overflow-wrap: anywhere;
`

/** A value to paste somewhere else, such as an address, with the button that copies it. */
export const CopyableText: React.FC<CopyableTextProps> = ({ value, copyLabel, className }) => (
  <span className={cx(rootCss, className)}>
    <span className={valueCss}>{value}</span>
    <CopyButton value={value} {...omitUndefined({ label: copyLabel })} />
  </span>
)
