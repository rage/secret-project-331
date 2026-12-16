"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { CREDIT_REGISTRATION_NS } from "../constants"

const zeroCss = css`
  color: var(--text-secondary);
`

const exceptionCss = css`
  font-weight: 600;
`

/** A count in a table cell: zeros recede, and a non-zero count of something gone wrong stands out. */
const CountText: React.FC<{ count: number; isException?: boolean }> = ({
  count,
  isException = false,
}) => {
  const { i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <span className={cx(count === 0 && zeroCss, isException && count > 0 && exceptionCss)}>
      {count.toLocaleString(i18n.language)}
    </span>
  )
}

export default CountText
