"use client"

import { css, cx, keyframes } from "@emotion/css"
import { CheckCircle, XmarkCircle } from "@vectopus/atlas-icons-react"
import React from "react"
import { mergeProps, useButton, useFocusRing, useHover, VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import CopyIcon from "../img/copy.svg"

/** `link` draws the button as quiet underlined text, for a secondary action in running content. */
export type CopyButtonAppearance = "button" | "link"

/** `small` is the 24px target beside an inline value; `medium` is the 32px corner button of a code block. */
export type CopyButtonSize = "small" | "medium"

export interface CopyButtonProps {
  /** Text placed on the clipboard when pressed. */
  value: string
  /** Accessible name and resting tooltip, e.g. "Copy user ID". Defaults to "Copy". */
  label?: string
  /** Visible content; defaults to a copy glyph. Overriding it opts out of the state icon swap. */
  children?: React.ReactNode
  /** Blocks the copy and swaps the tooltip to `disabledReason`, e.g. until a reveal step happens. */
  disabled?: boolean
  /** Tooltip shown in place of `label` while `disabled`. Required together with `disabled`. */
  disabledReason?: string
  /** Icon button (default) or underlined text. */
  appearance?: CopyButtonAppearance
  /** Target size of the icon button; ignored by the `link` appearance. Defaults to `small`. */
  size?: CopyButtonSize
  className?: string
  /** Lands on the button, the element a test presses. */
  "data-testid"?: string | undefined
}

const FALLBACK_POSITION = "fixed"
const EXEC_COMMAND_COPY = "copy"
const COPY_FAILED_MESSAGE = "Copy command was unsuccessful"
const POPOVER_MANUAL = "manual"
const RESET_DELAY_MS = 2000
const GLYPH_SIZE_PX = 16

// SCREAMING_CASE keys keep the string values out of the i18next literal-string lint.
const COPY_STATUS = {
  IDLE: "idle",
  COPIED: "copied",
  ERROR: "error",
} as const
type CopyStatus = (typeof COPY_STATUS)[keyof typeof COPY_STATUS]

const popIn = keyframes`
  from {
    transform: scale(0.6);
    opacity: 0;
  }
  to {
    transform: scale(1);
    opacity: 1;
  }
`

const wrapperCss = css`
  display: inline-flex;
  flex: none;
`

const rootCss = css`
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: var(--copy-button-target);
  min-height: var(--copy-button-target);
  padding: 0;
  border: 0;
  border-radius: var(--radius-1);
  background: none;
  color: var(--copy-button-fg);
  cursor: pointer;
  font: inherit;
  font-size: var(--font-size-1);
  line-height: 1;
  transition:
    color var(--duration-fast) var(--ease-standard),
    background-color var(--duration-fast) var(--ease-standard);

  &:hover,
  &[data-pressed="true"] {
    background: var(--copy-button-surface-hover);
    color: var(--copy-button-fg-hover);
  }
  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--copy-button-focus-ring);
    outline-offset: var(--focus-ring-offset);
  }
  &[aria-disabled="true"] {
    cursor: not-allowed;
    opacity: 0.5;
  }
  &[aria-disabled="true"]:hover {
    background: none;
    color: var(--copy-button-fg);
  }
`

const sizeCss: Record<CopyButtonSize, string> = {
  small: css`
    --copy-button-target: 24px;
  `,
  medium: css`
    --copy-button-target: 32px;
  `,
}

const withChildrenCss = css`
  padding-inline: var(--space-2);
`

const linkAppearanceCss = css`
  min-width: 0;
  min-height: 0;
  padding: 0;
  font-size: var(--font-size-0);
  line-height: 1.4;
  text-decoration: underline;
  text-underline-offset: 2px;

  &:hover,
  &[data-pressed="true"] {
    background: none;
  }
`

const glyphCss = css`
  display: inline-flex;
  animation: ${popIn} var(--duration-fast) var(--ease-standard);

  &[data-status="copied"] {
    color: var(--copy-button-success-fg);
  }
  &[data-status="error"] {
    color: var(--copy-button-error-fg);
  }

  @media (prefers-reduced-motion: reduce) {
    animation: none;
  }
`

const iconCss = css`
  width: ${GLYPH_SIZE_PX}px;
  height: ${GLYPH_SIZE_PX}px;
  color: currentColor;
`

// A manual popover sits in the top layer, so neither a scroll container's overflow nor a
// transformed ancestor (an animating dialog) clips or offsets it. Without popover support it is
// still fixed-positioned, which at least escapes the overflow.
const tooltipCss = css`
  position: fixed;
  inset: auto;
  margin: 0;
  overflow: visible;
  transform: translate(-50%, calc(-100% - var(--space-2)));
  padding: var(--space-1) var(--space-3);
  border: 0;
  border-radius: var(--radius-1);
  background: var(--copy-button-tooltip-surface);
  color: var(--copy-button-tooltip-fg);
  font-family: var(--font-sans);
  font-size: var(--font-size-1);
  line-height: 1.4;
  white-space: nowrap;
  pointer-events: none;
  display: none;

  &[data-show="true"] {
    display: block;
  }
`

// The components package can't depend on common's useCopyToClipboard, so this mirrors it: the
// async Clipboard API first, and on its absence or failure (permission, unfocused document,
// insecure context) execCommand, throwing only if that fails too.
async function writeToClipboard(value: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(value)
      return
    } catch {
      // execCommand below is the fallback.
    }
  }
  const textarea = document.createElement("textarea")
  textarea.value = value
  textarea.style.position = FALLBACK_POSITION
  textarea.style.opacity = "0"
  document.body.append(textarea)
  textarea.select()
  const succeeded = document.execCommand(EXEC_COMMAND_COPY)
  textarea.remove()
  if (!succeeded) {
    throw new Error(COPY_FAILED_MESSAGE)
  }
}

/** Opens the tooltip above the button's center while `isShown`, following it as the page scrolls. */
function useTooltipPlacement(
  isShown: boolean,
  buttonRef: React.RefObject<HTMLButtonElement | null>,
  tooltipRef: React.RefObject<HTMLSpanElement | null>,
) {
  React.useLayoutEffect(() => {
    const button = buttonRef.current
    const tooltip = tooltipRef.current
    if (!isShown || !button || !tooltip) {
      return
    }
    const hasPopover = typeof tooltip.showPopover === "function"
    const place = () => {
      const rect = button.getBoundingClientRect()
      tooltip.style.left = `${rect.left + rect.width / 2}px`
      tooltip.style.top = `${rect.top}px`
    }
    place()
    if (hasPopover) {
      tooltip.showPopover()
    }
    window.addEventListener("scroll", place, { capture: true, passive: true })
    window.addEventListener("resize", place)
    return () => {
      window.removeEventListener("scroll", place, { capture: true })
      window.removeEventListener("resize", place)
      if (hasPopover && tooltip.isConnected) {
        tooltip.hidePopover()
      }
    }
  }, [isShown, buttonRef, tooltipRef])
}

/**
 * Icon button that copies `value`, then shows a success check and a "Copied" tooltip for two
 * seconds and announces the result politely.
 *
 * @example
 * <span>{userId}</span> <CopyButton value={userId} label={t("copy-user-id")} />
 */
export const CopyButton: React.FC<CopyButtonProps> = ({
  value,
  label: labelProp,
  children,
  disabled = false,
  disabledReason,
  appearance = "button",
  size = "small",
  className,
  "data-testid": dataTestId,
}) => {
  const { t } = useTranslation("shared-module")
  const label = labelProp ?? t("copy-button.copy")
  const ref = React.useRef<HTMLButtonElement>(null)
  const tooltipRef = React.useRef<HTMLSpanElement>(null)
  const [status, setStatus] = React.useState<CopyStatus>(COPY_STATUS.IDLE)
  const timeoutRef = React.useRef<ReturnType<typeof setTimeout> | null>(null)

  React.useEffect(
    () => () => {
      if (timeoutRef.current) {
        clearTimeout(timeoutRef.current)
      }
    },
    [],
  )

  // Not react-aria's isDisabled: the native `disabled` it sets drops the button from the tab order
  // and suppresses hover, so nobody could reach disabledReason.
  const { buttonProps, isPressed } = useButton(
    {
      "aria-label": label,
      onPress: async () => {
        if (disabled) {
          return
        }
        let next: CopyStatus = COPY_STATUS.COPIED
        try {
          await writeToClipboard(value)
        } catch {
          next = COPY_STATUS.ERROR
        }
        setStatus(next)
        if (timeoutRef.current) {
          clearTimeout(timeoutRef.current)
        }
        timeoutRef.current = setTimeout(() => setStatus(COPY_STATUS.IDLE), RESET_DELAY_MS)
      },
    },
    ref,
  )
  const { hoverProps, isHovered } = useHover({})
  const { focusProps, isFocusVisible } = useFocusRing()

  const statusMessage =
    status === COPY_STATUS.COPIED
      ? t("copy-button.copied")
      : status === COPY_STATUS.ERROR
        ? t("copy-button.failed")
        : ""
  const tooltipText = disabled ? (disabledReason ?? label) : statusMessage || label
  const isTooltipShown = isHovered || isFocusVisible || status !== COPY_STATUS.IDLE

  useTooltipPlacement(isTooltipShown, ref, tooltipRef)

  return (
    <span className={wrapperCss}>
      <button
        {...mergeProps(buttonProps, hoverProps, focusProps)}
        ref={ref}
        className={cx(
          rootCss,
          sizeCss[size],
          children !== undefined && withChildrenCss,
          appearance === "link" && linkAppearanceCss,
          className,
        )}
        type="button"
        aria-disabled={disabled || undefined}
        data-pressed={isPressed}
        data-testid={dataTestId}
      >
        {children ?? (
          <span key={status} aria-hidden="true" className={glyphCss} data-status={status}>
            {status === COPY_STATUS.IDLE && <CopyIcon viewBox="0 0 24 24" className={iconCss} />}
            {status === COPY_STATUS.COPIED && <CheckCircle size={GLYPH_SIZE_PX} />}
            {status === COPY_STATUS.ERROR && <XmarkCircle size={GLYPH_SIZE_PX} />}
          </span>
        )}
      </button>
      <span
        ref={tooltipRef}
        popover={POPOVER_MANUAL}
        className={tooltipCss}
        data-show={isTooltipShown}
        aria-hidden="true"
      >
        {tooltipText}
      </span>
      <VisuallyHidden>
        <span aria-live="polite">{statusMessage}</span>
      </VisuallyHidden>
    </span>
  )
}
