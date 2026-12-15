"use client"

import { css, cx } from "@emotion/css"
import { ExclamationTriangle, InfoCircle } from "@vectopus/atlas-icons-react"
import React from "react"

export type NoticeTone = "warning" | "danger" | "info"

export interface NoticeProps {
  /** `danger` for a failure, `warning` for something to act on, `info` for a fact worth setting apart. */
  tone: NoticeTone
  /** One line that says what happened, e.g. "The last check failed". */
  title: React.ReactNode
  /** Replaces the tone's glyph; `null` drops it. */
  icon?: React.ReactNode
  /** Details under the title, often a compact `DescriptionList`. */
  children?: React.ReactNode
  className?: string
  "data-testid"?: string | undefined
}

const ICON_SIZE_PX = 16

const defaultIcons: Record<NoticeTone, React.ReactNode> = {
  warning: <ExclamationTriangle size={ICON_SIZE_PX} />,
  danger: <ExclamationTriangle size={ICON_SIZE_PX} />,
  info: <InfoCircle size={ICON_SIZE_PX} />,
}

const rootCss = css`
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  column-gap: var(--space-3);
  row-gap: var(--space-2);
  align-items: start;
  padding: var(--space-3) var(--space-3-5);
  border: 1px solid;
  border-radius: var(--surface-radius);
  color: var(--notice-fg);
  font-size: var(--font-size-1);
`

const toneCss: Record<NoticeTone, string> = {
  warning: css`
    border-color: var(--notice-warning-border);
    background: var(--notice-warning-surface);
    --notice-icon: var(--notice-warning-icon);
  `,
  danger: css`
    border-color: var(--notice-danger-border);
    background: var(--notice-danger-surface);
    --notice-icon: var(--notice-danger-icon);
  `,
  info: css`
    border-color: var(--notice-info-border);
    background: var(--notice-info-surface);
    --notice-icon: var(--notice-info-icon);
  `,
}

const iconCss = css`
  display: inline-flex;
  margin-block-start: calc((1lh - ${ICON_SIZE_PX}px) / 2);
  color: var(--notice-icon);
`

const titleCss = css`
  grid-column: -2;
  margin: 0;
  font-weight: 600;
  line-height: 1.4;
`

const bodyCss = css`
  grid-column: -2;
  min-width: 0;
`

const noIconCss = css`
  grid-template-columns: minmax(0, 1fr);
`

/**
 * A stored outcome set apart from the content around it, such as a failed check. For an error
 * thrown while loading, use `ErrorNotice`; for guidance, `Infobox`.
 *
 * @example
 * <Notice tone="danger" title="The last check failed">
 *   <DescriptionList size="compact" items={failureDetails} />
 * </Notice>
 */
export const Notice: React.FC<NoticeProps> = ({
  tone,
  title,
  icon,
  children,
  className,
  "data-testid": dataTestId,
}) => {
  const glyph = icon === undefined ? defaultIcons[tone] : icon
  return (
    <div
      className={cx(rootCss, toneCss[tone], glyph === null && noIconCss, className)}
      data-testid={dataTestId}
    >
      {glyph !== null ? (
        <span className={iconCss} aria-hidden="true">
          {glyph}
        </span>
      ) : null}
      <p className={titleCss}>{title}</p>
      {children !== undefined ? <div className={bodyCss}>{children}</div> : null}
    </div>
  )
}
