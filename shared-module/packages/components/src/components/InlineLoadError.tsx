"use client"

import { css, cx } from "@emotion/css"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "./Button"

export interface InlineLoadErrorProps {
  /** What could not be loaded, as a sentence: "Your courses on the old version could not be loaded." */
  children: React.ReactNode
  /** Adds a Retry button. */
  onRetry?: () => void
  isRetrying?: boolean
  /**
   * Announces the line politely. Only when it appears after the page has loaded; on first paint
   * a live region interrupts the page being read.
   */
  announce?: boolean
  className?: string
  "data-testid"?: string | undefined
}

const ICON_SIZE_PX = 16

const rootCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2) var(--space-3);
  margin: 0;
  color: var(--text-default);
  font-size: var(--type-meta-size);
  line-height: 1.5;
`

const messageCss = css`
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  min-width: 0;
`

const iconCss = css`
  display: inline-flex;
  flex: none;
  align-items: center;
  /* One line of the message tall, so the icon sits on its first line. */
  height: calc(var(--type-meta-size) * 1.5);
  color: var(--tone-danger-text);
`

/**
 * One quiet line for an optional part of a page that could not be loaded while the rest of the
 * page works. Use `ErrorNotice` when the failure is the page's main content or the reader needs
 * its details.
 */
export const InlineLoadError: React.FC<InlineLoadErrorProps> = ({
  children,
  onRetry,
  isRetrying = false,
  announce = false,
  className,
  "data-testid": dataTestId,
}) => {
  const { t } = useTranslation("errors")
  return (
    <div
      className={cx(rootCss, className)}
      role={announce ? "status" : undefined}
      data-testid={dataTestId}
    >
      <span className={messageCss}>
        <span className={iconCss} aria-hidden="true">
          <ExclamationTriangle size={ICON_SIZE_PX} />
        </span>
        <span>{children}</span>
      </span>
      {onRetry && (
        <Button variant="link" size="small" onPress={onRetry} isLoading={isRetrying}>
          {t("errorNotice.retry")}
        </Button>
      )}
    </div>
  )
}
