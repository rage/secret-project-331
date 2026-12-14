"use client"

import { css } from "@emotion/css"
import React from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

export interface EmptyValueProps {
  /** What a screen reader hears. Defaults to "None"; say what is missing where that helps. */
  label?: string
}

const dashCss = css`
  color: var(--text-muted);
`

const EM_DASH = "—"

/**
 * Stands in for a value that does not exist, in a table cell or beside a label: an em dash that a
 * screen reader hears as words. Never leave the cell blank instead.
 */
export const EmptyValue: React.FC<EmptyValueProps> = ({ label }) => {
  const { t } = useTranslation("shared-module")
  return (
    <span>
      <span aria-hidden className={dashCss}>
        {EM_DASH}
      </span>
      <VisuallyHidden>{label ?? t("empty-value.none")}</VisuallyHidden>
    </span>
  )
}
