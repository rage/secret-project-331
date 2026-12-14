"use client"

import { css, cx, keyframes } from "@emotion/css"
import { type QueuedToast, type ToastState, useToastQueue } from "@react-stately/toast"
import { BellXmark, CheckCircle, InfoCircle } from "@vectopus/atlas-icons-react"
import React, { useRef } from "react"
import { useButton, useFocusRing, useToast, useToastRegion } from "react-aria"
import { createPortal } from "react-dom"
import { useTranslation } from "react-i18next"

import { below } from "../../styles/breakpoints"
import { spinnerGlyphCss } from "../primitives/spinnerStyles"
import { type ToastContent, toastQueue, type ToastTone } from "./toastQueue"
import {
  TOAST_TEST_ID,
  toastDescriptionTestId,
  toastTextTestId,
  toastTitleTestId,
} from "./toastTestIds"

const ICON_SIZE_PX = 20
const CLOSE_SYMBOL = "×"

const regionCss = css`
  position: fixed;
  inset-block-end: var(--space-4);
  inset-inline-start: var(--space-4);
  z-index: var(--layer-toast);
  display: flex;
  /* The queue lists the newest toast first; it is drawn nearest the corner. */
  flex-direction: column-reverse;
  gap: var(--space-3);
  width: 400px;
  max-width: calc(100vw - 2 * var(--space-4));
  /* A portal escapes the host app's font styling. */
  font-family: var(--font-sans);
  outline: none;

  ${below("xs")} {
    inset-inline: var(--space-4);
    width: auto;
  }
`

const enter = keyframes`
  from {
    opacity: 0;
    transform: translateY(var(--space-3));
  }
`

const appear = keyframes`
  from {
    opacity: 0;
  }
`

const toastCss = css`
  display: flex;
  align-items: flex-start;
  gap: var(--space-3-5);
  box-sizing: border-box;
  padding: var(--space-4);
  border: 1px solid var(--border-raised);
  border-inline-start: var(--space-2) solid var(--toast-accent);
  border-radius: var(--radius-3);
  background: var(--surface-raised);
  color: var(--text-default);
  box-shadow: var(--elevation-3);
  animation: ${enter} var(--duration-base) var(--ease-entrance);

  &[data-focus-visible] {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }

  @media (prefers-reduced-motion: reduce) {
    animation: none;
  }

  @media (forced-colors: active) {
    border-color: CanvasText;
  }
`

/** A request that settles at once would otherwise flash its loading toast. */
const LOADING_REVEAL_DELAY_MS = 400

const toastLoadingCss = css`
  animation: ${appear} var(--duration-slow) var(--ease-standard) ${LOADING_REVEAL_DELAY_MS}ms
    backwards;

  @media (prefers-reduced-motion: reduce) {
    animation: ${appear} 1ms linear ${LOADING_REVEAL_DELAY_MS}ms backwards;
  }
`

const TONE_CSS: Record<ToastTone, string> = {
  success: css`
    --toast-accent: var(--tone-success-border);
    --toast-title: var(--tone-success-text);
  `,
  info: css`
    --toast-accent: var(--tone-info-border);
    --toast-title: var(--tone-info-text);
  `,
  error: css`
    --toast-accent: var(--tone-danger-border);
    --toast-title: var(--tone-danger-text);
  `,
  loading: css`
    --toast-accent: var(--tone-neutral-border);
    --toast-title: var(--text-default);
  `,
}

const iconCss = css`
  display: flex;
  flex: none;
  /* Centers the icon on the title's first line. */
  height: calc(var(--font-size-2) * 1.4);
  align-items: center;
  color: var(--toast-accent);
`

const textCss = css`
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
`

const titleCss = css`
  color: var(--toast-title);
  font-size: var(--font-size-2);
  font-weight: 600;
  line-height: 1.4;
`

const descriptionCss = css`
  margin-top: var(--space-1);
  color: var(--text-muted);
  font-size: var(--font-size-1);
  line-height: 1.4;
`

const closeButtonCss = css`
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  width: var(--space-5);
  height: var(--space-5);
  /* Pulls the 32 px target into the padding so the glyph lines up with the title. */
  margin: calc(var(--space-2) * -1) calc(var(--space-3) * -1) calc(var(--space-2) * -1) 0;
  padding: 0;
  border: none;
  border-radius: var(--radius-1);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--font-size-4);
  line-height: 1;
  cursor: pointer;

  &:hover {
    background: var(--color-gray-75);
    color: var(--text-default);
  }

  &[data-focus-visible] {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: 0;
  }
`

const TONE_ICON: Record<Exclude<ToastTone, "loading">, React.ComponentType<{ size?: number }>> = {
  success: CheckCircle,
  info: InfoCircle,
  error: BellXmark,
}

const CloseButton: React.FC<{ "aria-label": string; onPress: () => void }> = (props) => {
  const ref = useRef<HTMLButtonElement>(null)
  const { buttonProps } = useButton(props, ref)
  const { focusProps, isFocusVisible } = useFocusRing()
  return (
    <button
      {...buttonProps}
      {...focusProps}
      ref={ref}
      className={closeButtonCss}
      data-focus-visible={isFocusVisible || undefined}
    >
      <span aria-hidden="true">{CLOSE_SYMBOL}</span>
    </button>
  )
}

interface ToastProps {
  toast: QueuedToast<ToastContent>
  state: ToastState<ToastContent>
}

const Toast: React.FC<ToastProps> = ({ toast, state }) => {
  const { t } = useTranslation("shared-module")
  const ref = useRef<HTMLDivElement>(null)
  const { toastProps, contentProps, titleProps, descriptionProps } = useToast({ toast }, state, ref)
  const { focusProps, isFocusVisible } = useFocusRing()
  const { tone, title, description, isDismissable } = toast.content
  const isError = tone === "error"
  const Icon = tone === "loading" ? null : TONE_ICON[tone]

  return (
    // `useToastRegion` finds its toasts by this role to move focus when one closes.
    <div
      {...toastProps}
      {...focusProps}
      {...(description === undefined ? { "aria-describedby": undefined } : {})}
      ref={ref}
      className={cx(toastCss, TONE_CSS[tone], tone === "loading" && toastLoadingCss)}
      data-focus-visible={isFocusVisible || undefined}
      data-testid={TOAST_TEST_ID}
    >
      <span className={iconCss} aria-hidden="true">
        {Icon ? <Icon size={ICON_SIZE_PX} /> : <span className={spinnerGlyphCss("md", "accent")} />}
      </span>
      <div
        {...contentProps}
        // Only an error may interrupt; `useToast` makes every toast an alert.
        role={isError ? "alert" : "status"}
        aria-live={isError ? "assertive" : "polite"}
        className={textCss}
        data-testid={toastTextTestId(tone)}
      >
        <div {...titleProps} className={titleCss} data-testid={toastTitleTestId(tone)}>
          {title}
        </div>
        {description !== undefined && (
          <div
            {...descriptionProps}
            className={descriptionCss}
            data-testid={toastDescriptionTestId(tone)}
          >
            {description}
          </div>
        )}
      </div>
      {isDismissable && (
        <CloseButton aria-label={t("close")} onPress={() => state.close(toast.key)} />
      )}
    </div>
  )
}

const ToastRegionContent: React.FC<{ state: ToastState<ToastContent> }> = ({ state }) => {
  const { t } = useTranslation("shared-module")
  const ref = useRef<HTMLDivElement>(null)
  const { regionProps } = useToastRegion({ "aria-label": t("toast.notifications") }, state, ref)
  return (
    <div {...regionProps} ref={ref} className={regionCss}>
      {state.visibleToasts.map((toast) => (
        <Toast key={toast.key} toast={toast} state={state} />
      ))}
    </div>
  )
}

/**
 * Where the toasts from `showToast` appear: a landmark in the bottom corner, portalled to the
 * body. Mount exactly one, high in the app. The close timers stop while the pointer or keyboard
 * focus is inside it; F6 moves focus to it.
 */
export const ToastRegion: React.FC = () => {
  const state = useToastQueue(toastQueue)
  if (state.visibleToasts.length === 0) {
    return null
  }
  return createPortal(<ToastRegionContent state={state} />, document.body)
}
