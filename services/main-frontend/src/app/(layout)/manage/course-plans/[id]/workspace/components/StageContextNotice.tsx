"use client"

import { css, cx } from "@emotion/css"
import type { ReactNode } from "react"
import { useTranslation } from "react-i18next"

import { baseTheme } from "@/shared-module/common/styles"

const noticeStyles = css`
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  padding: 0.85rem 1rem;
  margin: 0 0 1rem 0;
  border-radius: 10px;
  background: ${baseTheme.colors.gray[50]};
  border: 1px solid ${baseTheme.colors.gray[200]};
  border-left: 3px solid ${baseTheme.colors.gray[300]};
`

const highlightedNoticeStyles = css`
  background: ${baseTheme.colors.primary[100]};
  border-color: ${baseTheme.colors.gray[200]};
  border-left-color: ${baseTheme.colors.green[400]};
`

const eyebrowStyles = css`
  font-size: 0.7rem;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: ${baseTheme.colors.gray[500]};
  margin: 0;
`

const titleStyles = css`
  font-size: 1rem;
  font-weight: 600;
  color: ${baseTheme.colors.gray[800]};
  margin: 0;
`

const bodyStyles = css`
  font-size: 0.9rem;
  color: ${baseTheme.colors.gray[600]};
  margin: 0;
  line-height: 1.5;
`

const actionRowStyles = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-top: 0.35rem;
`

interface StageContextNoticeProps {
  eyebrow: string
  title: string
  body: string
  actions?: ReactNode
  /** Tinted green, for a stage that is still ahead. */
  isHighlighted?: boolean
}

/** Notice under the stage title that explains how the viewed stage relates to the plan's progress. */
export default function StageContextNotice({
  eyebrow,
  title,
  body,
  actions,
  isHighlighted = false,
}: StageContextNoticeProps) {
  const { t } = useTranslation()
  return (
    <aside
      className={cx(noticeStyles, isHighlighted && highlightedNoticeStyles)}
      aria-label={t("course-plans-stage-context-aria-label")}
    >
      <p className={eyebrowStyles}>{eyebrow}</p>
      <p className={titleStyles}>{title}</p>
      <p className={bodyStyles}>{body}</p>
      {actions && <div className={actionRowStyles}>{actions}</div>}
    </aside>
  )
}
