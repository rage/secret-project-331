import { css } from "@emotion/css"
import React, { useId } from "react"

import { Spinner } from "@/shared-module/components/components/Spinner"

import { regionCss } from "../styles"

const headerCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-3) var(--space-4);
  background: var(--color-clear-100);
  border-bottom: 1px solid var(--color-clear-400);

  @media (max-width: 479.98px) {
    padding-inline: var(--space-3);
  }
`

const titleCss = css`
  margin: 0;
  font-size: var(--font-size-1);
  font-weight: 600;
  color: var(--color-gray-700);
`

const bodyCss = css`
  padding: var(--space-4);

  &:empty {
    display: none;
  }

  @media (max-width: 479.98px) {
    padding: var(--space-3);
  }
`

interface OutputPanelProps {
  title: string
  /** Shows a spinner next to the title. */
  busy: boolean
  children?: React.ReactNode
}

/** The titled box under the buttons that shows a Run's output or the test results. */
export const OutputPanel: React.FC<OutputPanelProps> = ({ title, busy, children }) => {
  const titleId = useId()
  return (
    <section className={regionCss} aria-labelledby={titleId}>
      <div className={headerCss}>
        <h3 id={titleId} className={titleCss}>
          {title}
        </h3>
        {busy && <Spinner size="sm" />}
      </div>
      <div className={bodyCss}>{children}</div>
    </section>
  )
}
