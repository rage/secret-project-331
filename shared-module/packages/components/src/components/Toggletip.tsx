"use client"

import { css, cx } from "@emotion/css"
import { useOverlayTriggerState } from "@react-stately/overlays"
import React, { useCallback, useEffect, useId, useRef } from "react"
import { useHover, useInteractOutside } from "react-aria"

import { includeIf } from "../lib/utils/nullability"
import { Button, type ButtonDomProps } from "./Button"

const OPEN_DELAY_MS = 150
/** WCAG 1.4.13: long enough for the pointer to cross from the trigger into the content. */
const CLOSE_GRACE_MS = 300

const OPEN_REASON = { HOVER: "hover", FOCUS: "focus", PRESS: "press" } as const
type OpenReason = (typeof OPEN_REASON)[keyof typeof OPEN_REASON]

/** At most one toggletip is open on the page; opening another closes this one. */
let closeOpenToggletip: (() => void) | null = null

const contentCss = css`
  z-index: var(--layer-popover, 30);
  background: var(--color-white, #fff);
  color: var(--color-gray-700);
  border: 1px solid var(--color-gray-400);
  border-radius: 8px;
  padding: var(--space-3) var(--space-4);
  box-shadow: 0 8px 24px rgb(10 15 23 / 25%);
  font-size: var(--font-size-1);
  line-height: 1.4;
  text-align: start;

  &[hidden] {
    display: none;
  }

  @media (forced-colors: active) {
    border-color: CanvasText;
  }
`

/** Keeps an icon next to text centered; inline wrappers would add line-box padding around it. */
const triggerCss = css`
  & > span > span {
    display: flex;
    align-items: center;
  }
`

const triggerContentCss = css`
  display: inline-flex;
  align-items: center;
`

export interface ToggletipProps {
  /** Accessible name of the trigger button. */
  "aria-label": string
  /** What the trigger shows, such as "?" or an icon; hidden from assistive technology. */
  trigger: React.ReactNode
  /** The explanation, rendered right after the trigger and hidden while closed. */
  children: React.ReactNode
  /**
   * Ids of the parts of `children` that describe the trigger; defaults to all of it. `null` when
   * the content only repeats the trigger's name.
   */
  describedBy?: string | null
  /**
   * Whether keyboard focus opens it. `false` leaves opening to press and hover; the description
   * still reaches screen readers on focus.
   */
  opensOnFocus?: boolean
  triggerClassName?: string
  /** Positions the content; its nearest positioned ancestor is the consumer's to choose. */
  contentClassName?: string
}

/**
 * A button that shows a short explanation on hover, press and, by default, keyboard focus: a
 * toggletip, not a tooltip. The content stays in the DOM after the button, unportalled, as its
 * description.
 * Use `Tooltip` for a "?" whose content may float over other content in a popover.
 */
export const Toggletip: React.FC<ToggletipProps> = ({
  "aria-label": ariaLabel,
  trigger,
  children,
  describedBy,
  opensOnFocus = true,
  triggerClassName,
  contentClassName,
}) => {
  const contentId = useId()
  const triggerRef = useRef<HTMLButtonElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const state = useOverlayTriggerState({})
  const reasonRef = useRef<OpenReason | null>(null)
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const isPointerFocusRef = useRef(false)

  const clearTimer = () => {
    if (timerRef.current !== null) {
      clearTimeout(timerRef.current)
      timerRef.current = null
    }
  }

  const close = useCallback(() => {
    clearTimer()
    reasonRef.current = null
    state.close()
  }, [state])

  const closeRef = useRef(close)
  closeRef.current = close
  const closeThis = useRef(() => closeRef.current()).current

  const open = (reason: OpenReason) => {
    clearTimer()
    reasonRef.current = reason
    if (closeOpenToggletip !== null && closeOpenToggletip !== closeThis) {
      closeOpenToggletip()
    }
    closeOpenToggletip = closeThis
    state.open()
  }

  const closeAfterGrace = () => {
    if (reasonRef.current !== OPEN_REASON.HOVER) {
      return
    }
    clearTimer()
    timerRef.current = setTimeout(close, CLOSE_GRACE_MS)
  }

  useEffect(
    () => () => {
      clearTimer()
      if (closeOpenToggletip === closeThis) {
        closeOpenToggletip = null
      }
    },
    [closeThis],
  )

  useEffect(() => {
    if (!state.isOpen) {
      if (closeOpenToggletip === closeThis) {
        closeOpenToggletip = null
      }
      return
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") {
        return
      }
      if (contentRef.current?.contains(document.activeElement)) {
        triggerRef.current?.focus()
      }
      close()
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [state.isOpen, close, closeThis])

  useInteractOutside({
    ref: contentRef,
    isDisabled: !state.isOpen,
    onInteractOutside: (event) => {
      if (!triggerRef.current?.contains(event.target as Node)) {
        close()
      }
    },
  })

  const { hoverProps: triggerHoverProps } = useHover({
    onHoverStart: () => {
      clearTimer()
      if (!state.isOpen) {
        timerRef.current = setTimeout(() => open(OPEN_REASON.HOVER), OPEN_DELAY_MS)
      }
    },
    onHoverEnd: () => {
      if (!state.isOpen) {
        clearTimer()
      }
      closeAfterGrace()
    },
  })
  const { hoverProps: contentHoverProps } = useHover({
    onHoverStart: clearTimer,
    onHoverEnd: closeAfterGrace,
  })

  const isOutside = (target: EventTarget | null) =>
    target instanceof Node &&
    !triggerRef.current?.contains(target) &&
    !contentRef.current?.contains(target)

  const markPointerFocus = () => {
    isPointerFocusRef.current = true
  }

  return (
    <>
      <Button
        ref={triggerRef}
        variant="icon"
        size="small"
        aria-label={ariaLabel}
        {...includeIf(describedBy !== null, { "aria-describedby": describedBy ?? contentId })}
        className={cx(triggerCss, triggerClassName)}
        onPress={(event) => {
          // Hover and focus opened it only provisionally, so the press pins it instead of closing it.
          const pins =
            !state.isOpen ||
            reasonRef.current === OPEN_REASON.FOCUS ||
            (reasonRef.current === OPEN_REASON.HOVER && event.pointerType === "mouse")
          if (pins) {
            open(OPEN_REASON.PRESS)
          } else {
            close()
          }
        }}
        onPointerDown={markPointerFocus}
        onFocus={() => {
          // Pointer focus is followed by a press, which decides for itself.
          if (opensOnFocus && !isPointerFocusRef.current && !state.isOpen) {
            open(OPEN_REASON.FOCUS)
          }
          isPointerFocusRef.current = false
        }}
        onBlur={(event) => {
          isPointerFocusRef.current = false
          // `null` is a click on something unfocusable, which useInteractOutside handles; it may
          // be inside the content.
          if (state.isOpen && event.relatedTarget !== null && isOutside(event.relatedTarget)) {
            close()
          }
        }}
        domProps={
          {
            ...triggerHoverProps,
            onMouseDown: markPointerFocus,
            "aria-expanded": state.isOpen,
          } as ButtonDomProps
        }
      >
        <span aria-hidden="true" className={triggerContentCss}>
          {trigger}
        </span>
      </Button>
      <div
        {...contentHoverProps}
        ref={contentRef}
        id={contentId}
        hidden={!state.isOpen}
        // It repeats the trigger's name, which a screen reader has just read.
        aria-hidden={describedBy === null ? true : undefined}
        className={cx(contentCss, contentClassName)}
      >
        {children}
      </div>
    </>
  )
}
