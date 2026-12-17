"use client"

import { css, cx } from "@emotion/css"
import { useOverlayTriggerState } from "@react-stately/overlays"
import { AnimatePresence, motion, useIsPresent, useReducedMotion } from "motion/react"
import React from "react"
import { mergeProps, Overlay, useDialog, useModalOverlay } from "react-aria"
import { useTranslation } from "react-i18next"

import { omitUndefined } from "../lib/utils/nullability"
import { registerOpenModal } from "../lib/utils/openModals"
import { below } from "../styles/breakpoints"
import { DURATION_MS } from "../styles/motion"
import { Button, type ButtonProps } from "./Button"

export type DialogSize = "small" | "normal" | "wide"
export type DialogPadding = "normal" | "none"
export type DialogRole = "dialog" | "alertdialog"
export type DialogExit = "fade" | "handoff"
/** Where the surface sits on the screen; see `DialogProps.placement`. */
export type DialogPlacement = "center" | "top"

export type DialogLabelling =
  | {
      /** Heading rendered at the top of the dialog; also names the dialog via `aria-labelledby`. */
      title: React.ReactNode
      /**
       * A secondary line under the title that says what the dialog holds, e.g. "14 files, 3
       * changed since the last sync". Describes the dialog via `aria-describedby`.
       */
      description?: React.ReactNode
      "aria-label"?: undefined
      /**
       * Small buttons beside the title, for tools on the body (download, copy) rather than ways to
       * finish the dialog, which belong in `actions`.
       */
      headerActions?: readonly [DialogAction, ...DialogAction[]]
    }
  | {
      title?: undefined
      description?: undefined
      /** Accessible name for the dialog when no visible `title` is rendered. */
      "aria-label": string
      headerActions?: undefined
    }

/**
 * One footer or header button of a dialog.
 *
 * Accepts the `Button` props that make sense for a dialog action; `size` and layout are owned by
 * the dialog. `label` is the visible text and the accessible name.
 */
export type DialogAction = Omit<ButtonProps, "size" | "children" | "className" | "aria-label"> & {
  label: string
}

type DialogFooter =
  | {
      /** Slot for arbitrary footer content; stacks its children full width on narrow screens. */
      footer?: React.ReactNode
      actions?: undefined
    }
  | {
      footer?: undefined
      /** At least one action; rendered left to right, so put the primary action last. */
      actions: readonly [DialogAction, ...DialogAction[]]
    }

export type DialogProps = DialogLabelling &
  DialogFooter & {
    open: boolean
    onClose: () => void
    children: React.ReactNode
    /** Width cap: `small` 480px, `normal` 700px (default), `wide` 1200px; never over 95vw. */
    size?: DialogSize
    /**
     * `"top"` pins the surface's top edge near the top of the screen, so a dialog whose height
     * changes, such as a flow of steps, grows downward instead of jumping. Defaults to `"center"`.
     */
    placement?: DialogPlacement
    /**
     * Footer content set apart at the start of the row, such as Close beside Back and Next at the
     * end. Works with `footer` and `actions`; with it, `actions` keep their own widths.
     */
    footerStart?: React.ReactNode
    /**
     * Space between the surface's edge and the body, set via `--dialog-padding`. `"none"` lets
     * children run flush to the edge (a toolbar, a table, an editor); the header and footer keep
     * their inset either way. Reach for a different value through `className`. A body whose panes
     * scroll on their own, such as a list beside a document, sets its own height: the body area
     * has none to inherit, so it would otherwise scroll as a whole.
     */
    padding?: DialogPadding
    /**
     * `"alertdialog"` wires `aria-describedby` to the content and announces it on open; use it
     * for a short interrupting message, not for a surface the user has to work through.
     */
    role?: DialogRole
    /**
     * Whether the body holds text beyond the name already given by `title`/`aria-label`. `false`
     * drops `alertdialog`'s auto `aria-describedby` wiring, so a screen reader isn't asked to
     * announce the exact same string as both name and description. No effect on `role="dialog"`.
     */
    hasDescription?: boolean
    /**
     * How the surface and scrim animate on close. `"handoff"` drops the scrim immediately
     * instead of fading it, so it never doubles up with an incoming dialog's own scrim while
     * both are mid-transition. Leave it unset unless another dialog is about to replace this one.
     */
    exit?: DialogExit
    /**
     * Runs once the closed dialog has finished animating out and unmounted, so a caller that
     * keeps the element rendered for the exit can drop it at the right moment.
     */
    onExitComplete?: () => void
    /** Whether clicking the underlay closes the dialog. */
    isDismissable?: boolean
    /** Whether Escape is ignored instead of closing the dialog. */
    isKeyboardDismissDisabled?: boolean
    /** Hides the visible close button in the top corner. */
    showCloseButton?: boolean
    className?: string
    /** Sets `lang` on the dialog root for correct screen reader pronunciation. */
    lang?: string | undefined
    "data-testid"?: string | undefined
  }

const CLOSE_SYMBOL = "×"

// motion/react's `ease` takes bezier control points, not the CSS strings in styles/motion.ts.
const EASE_ENTRANCE = [0.05, 0.7, 0.1, 1] as const
const EASE_EXIT = [0.3, 0, 0.8, 0.15] as const
const EASE_STANDARD = [0.2, 0, 0, 1] as const

// motion.div/AnimatePresence aren't recognized as native DOM elements by the i18next lint
// rule, so even these non-user-facing literal prop values need named constants to pass it.
const ANIMATE_PRESENCE_MODE = "sync"
const ARIA_MODAL_VALUE = "true"

const enterTransition = { duration: DURATION_MS.deliberate / 1000, ease: EASE_ENTRANCE }
// Mirrors tokens.ts's --duration-exit-deliberate: 70% of the entrance duration.
const exitTransition = { duration: (DURATION_MS.deliberate * 0.7) / 1000, ease: EASE_EXIT }
const reducedTransition = { duration: DURATION_MS.instant / 1000, ease: EASE_STANDARD }

const underlayCss = css`
  position: fixed;
  inset: 0;
  z-index: var(--layer-overlay);
  background: var(--scrim);
  display: flex;
  align-items: center;
  justify-content: center;
`

const underlayTopCss = css`
  align-items: flex-start;
  padding-top: var(--space-7);
`

const surfaceCss = css`
  position: relative;
  display: flex;
  flex-direction: column;
  width: min(95vw, var(--dialog-width-cap));
  max-height: 90vh;
  overflow: hidden;
  background: var(--dialog-surface);
  color: var(--dialog-fg);
  border-radius: var(--surface-radius);
  outline: none;

  /* Forced colours paint the surface and the page behind it the same Canvas; this is the edge. */
  @media (forced-colors: active) {
    border: 1px solid CanvasText;
  }
`

const surfaceTopCss = css`
  max-height: calc(100vh - var(--space-7) * 2);
`

const sizeCss: Record<DialogSize, string> = {
  /* For a short form such as a one-time code; full padding under so little body detaches its last
     line from the footer. */
  small: css`
    --dialog-width-cap: 480px;
    --dialog-body-padding-bottom: var(--space-4);
  `,
  normal: css`
    --dialog-width-cap: 700px;
  `,
  wide: css`
    --dialog-width-cap: 1200px;
  `,
}

const edgePaddingCss = css`
  --dialog-edge-padding: var(--space-5);

  ${below("xs")} {
    --dialog-edge-padding: var(--space-4);
  }
`

const paddingCss: Record<DialogPadding, string> = {
  normal: css`
    --dialog-padding: var(--dialog-edge-padding);
    --dialog-gap-below-header: var(--space-4);
    --dialog-close-clearance: 3.5rem;
  `,
  none: css`
    --dialog-padding: 0;
    --dialog-gap-below-header: 0;
    --dialog-close-clearance: 0px;
  `,
}

const headerCss = css`
  flex: none;
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  padding: var(--dialog-edge-padding);
  padding-bottom: var(--space-4);

  &[data-has-title="true"] {
    border-bottom: 1px solid var(--dialog-rule);
  }

  /* Floats over the body so an untitled dialog does not spend a row on the close button. */
  &[data-has-title="false"] {
    position: absolute;
    top: var(--space-3);
    inset-inline-end: var(--space-3);
    z-index: 1;
    padding: 0;
  }

  &[data-has-title="false"] > button {
    margin: 0;
  }
`

const titleBlockCss = css`
  flex: 1 1 auto;
  min-width: 0;
  display: grid;
  gap: var(--space-1);
`

const titleCss = css`
  margin: 0;
  font-size: var(--font-size-4);
  font-weight: 600;
  line-height: 1.3;
  overflow-wrap: break-word;
`

const descriptionCss = css`
  margin: 0;
  color: var(--dialog-description-fg);
  font-size: var(--font-size-1);
  line-height: 1.4;
`

/** Centred on the close button's row, which is taller than a small button. */
const headerActionsCss = css`
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: var(--space-6);
`

const closeButtonCss = css`
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  width: var(--space-6);
  height: var(--space-6);
  margin-block-start: calc(var(--space-3) * -1);
  margin-inline-end: calc(var(--space-3) * -1);
  padding: 0;
  border: none;
  border-radius: 50%;
  background: none;
  cursor: pointer;
  font-size: var(--font-size-4);
  line-height: 1;
  color: var(--dialog-fg);
  transition: background-color 0.2s ease;

  &:hover {
    background-color: var(--dialog-close-surface-hover);
  }

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--dialog-focus-ring);
    outline-offset: var(--focus-ring-offset);
  }
`

const contentCss = css`
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  overflow-wrap: break-word;
  padding: var(--dialog-padding);
  padding-bottom: var(--dialog-body-padding-bottom, var(--dialog-padding));

  &[data-below-header="true"] {
    padding-top: var(--dialog-gap-below-header);
  }

  &[data-close-overlay="true"] {
    padding-inline-end: var(--dialog-close-clearance);
  }
`

const footerCss = css`
  flex: none;
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-4) var(--dialog-edge-padding) var(--dialog-edge-padding);
  border-top: 1px solid var(--dialog-rule);

  ${below("xs")} {
    flex-direction: column;

    & > * {
      width: 100%;
    }
  }
`

const footerStartCss = css`
  display: flex;
  gap: var(--space-3);
  margin-inline-end: auto;

  ${below("xs")} {
    flex-direction: column;
    margin-inline-end: 0;

    & > * {
      width: 100%;
    }
  }
`

const actionCss = css`
  flex: 1 1 0;

  /* On a column main axis that zero basis becomes a zero height and overrides the button's own,
     leaving an action the height of its text. */
  ${below("xs")} {
    flex: 0 0 auto;
  }
`

/**
 * Accessible modal dialog built on react-aria `useModalOverlay` + `useDialog`.
 *
 * Focus is trapped inside while open and restored to the trigger on close, the
 * background is scroll locked and hidden from assistive technology, and Escape
 * closes. Reflows without horizontal overflow down to 320px viewports. The surface and
 * scrim animate open and closed, cross-fading instead of moving under `prefers-reduced-motion`.
 *
 * The footer is either arbitrary `footer` content or an `actions` row of buttons described as
 * data; two or more share the footer width evenly, a lone action keeps its own width at the end of
 * the row. A dialog whose body is a form should submit through
 * `actions`, not a button rendered in `children` — `actions` is what positions, sizes, and stacks
 * it consistently on narrow screens. For a confirm/cancel action pair, prefer the `ConfirmDialog`
 * preset over assembling `actions` by hand.
 *
 * @example
 * <Dialog open={open} onClose={close} title="Import log" description="14 entries" size="wide">
 *   <DocumentBrowser />
 * </Dialog>
 * <Dialog
 *   open={open}
 *   onClose={close}
 *   title={t("look-into-this")}
 *   size="wide"
 *   placement="top"
 *   footerStart={<Button variant="secondary" onPress={close}>{t("close")}</Button>}
 *   footer={<Button onPress={next}>{t("next")}</Button>}
 * >
 *   <Stepper steps={steps} currentStep={step} />
 * </Dialog>
 */
export const Dialog: React.FC<DialogProps> = (props) => (
  // AnimatePresence keeps the outgoing dialog mounted through its exit animation, which is why
  // the overlay stack (focus trap, scroll lock, focus-on-mount) lives in a keyed inner component
  // rather than an early `return null`.
  <AnimatePresence
    mode={ANIMATE_PRESENCE_MODE}
    {...omitUndefined({ onExitComplete: props.onExitComplete })}
  >
    {props.open && <OpenDialog key="dialog" {...props} />}
  </AnimatePresence>
)

const OpenDialog: React.FC<DialogProps> = ({
  title,
  description,
  "aria-label": ariaLabel,
  headerActions,
  onClose,
  children,
  size = "normal",
  placement = "center",
  padding = "normal",
  role = "dialog",
  hasDescription = true,
  exit = "fade",
  isDismissable = false,
  isKeyboardDismissDisabled = false,
  showCloseButton = true,
  footer,
  footerStart,
  actions,
  className,
  lang,
  "data-testid": dataTestId,
}) => {
  const { t } = useTranslation("shared-module")
  const ref = React.useRef<HTMLDivElement>(null)
  const titleId = React.useId()
  const descriptionId = React.useId()
  const hasDescriptionLine = description !== undefined
  const hasTitle = title !== undefined
  const shouldReduceMotion = !!useReducedMotion()
  // Releases react-aria's focus containment for the duration of the exit animation, so a dialog
  // that replaces this one can take focus while both are briefly mounted. Restoration stays armed.
  const isExiting = !useIsPresent()

  // Closed as soon as the exit starts: that lifts the inert outside, so focus moved to the page
  // meanwhile (see runWhenNoModalOpen) lands.
  const state = useOverlayTriggerState({
    isOpen: !isExiting,
    onOpenChange: (isOpen) => {
      if (!isOpen) {
        onClose()
      }
    },
  })
  const { modalProps, underlayProps } = useModalOverlay(
    { isDismissable, isKeyboardDismissDisabled },
    state,
    ref,
  )
  const { dialogProps: dialogPropsFromHook, contentProps } = useDialog(
    hasTitle
      ? { role, "aria-labelledby": titleId }
      : omitUndefined({ role, "aria-label": ariaLabel }),
    ref,
  )
  // react-aria always wires alertdialog's aria-describedby to the content div; drop it when that
  // content is only the name again, so a screen reader isn't asked to announce the name twice.
  const dialogProps = hasDescriptionLine
    ? { ...dialogPropsFromHook, "aria-describedby": descriptionId }
    : hasDescription
      ? dialogPropsFromHook
      : omitUndefined({ ...dialogPropsFromHook, "aria-describedby": undefined })

  // Declared after the modal hooks so their cleanup (lifting the inert) runs first.
  React.useEffect(() => {
    const surface = ref.current
    if (isExiting || surface === null) {
      return
    }
    return registerOpenModal(surface)
  }, [isExiting])

  const underlayTransition = shouldReduceMotion ? reducedTransition : exitTransition

  // react-aria types these as generic DOMAttributes, which declares style and
  // onAnimationStart/onDrag* with shapes that motion/react's motion.div rejects (it redefines
  // the handlers for its own gesture API, and disallows an explicitly optional style). None of
  // these hooks ever actually set any of the four.
  const {
    style: _underlayStyle,
    onAnimationStart: _underlayOnAnimationStart,
    onDrag: _underlayOnDrag,
    onDragStart: _underlayOnDragStart,
    onDragEnd: _underlayOnDragEnd,
    ...motionSafeUnderlayProps
  } = underlayProps
  const {
    style: _surfaceStyle,
    onAnimationStart: _surfaceOnAnimationStart,
    onDrag: _surfaceOnDrag,
    onDragStart: _surfaceOnDragStart,
    onDragEnd: _surfaceOnDragEnd,
    ...motionSafeSurfaceProps
  } = mergeProps(modalProps, dialogProps)

  return (
    // The hooks above run outside the Overlay, so its own containment is never switched on by them.
    <Overlay isExiting={isExiting} shouldContainFocus>
      <motion.div
        {...motionSafeUnderlayProps}
        className={cx(underlayCss, placement === "top" && underlayTopCss)}
        initial={shouldReduceMotion ? false : { opacity: 0 }}
        animate={{
          opacity: 1,
          transition: shouldReduceMotion ? reducedTransition : enterTransition,
        }}
        exit={{ opacity: 0, transition: exit === "handoff" ? { duration: 0 } : underlayTransition }}
      >
        <motion.div
          {...motionSafeSurfaceProps}
          // react-aria omits aria-modal because of a Safari-in-iframe focus
          // bug; we target regular browsing contexts where it improves screen
          // reader modality announcements.
          aria-modal={ARIA_MODAL_VALUE}
          ref={ref}
          lang={lang}
          data-testid={dataTestId}
          className={cx(
            surfaceCss,
            placement === "top" && surfaceTopCss,
            sizeCss[size],
            edgePaddingCss,
            paddingCss[padding],
            className,
          )}
          initial={shouldReduceMotion ? false : { opacity: 0, y: 8, scale: 0.98 }}
          animate={
            shouldReduceMotion
              ? { opacity: 1, transition: reducedTransition }
              : { opacity: 1, y: 0, scale: 1, transition: enterTransition }
          }
          exit={
            shouldReduceMotion
              ? { opacity: 0, transition: reducedTransition }
              : { opacity: 0, y: 4, scale: 0.98, transition: exitTransition }
          }
        >
          {(hasTitle || showCloseButton) && (
            <div className={headerCss} data-has-title={hasTitle}>
              {hasTitle && (
                <div className={titleBlockCss}>
                  <h2 id={titleId} className={titleCss}>
                    {title}
                  </h2>
                  {hasDescriptionLine && (
                    <p id={descriptionId} className={descriptionCss}>
                      {description}
                    </p>
                  )}
                </div>
              )}
              {headerActions !== undefined && (
                <div className={headerActionsCss}>
                  {headerActions.map(({ label, ...buttonProps }, index) => (
                    <Button key={index} {...buttonProps} size="small">
                      {label}
                    </Button>
                  ))}
                </div>
              )}
              {showCloseButton && (
                <button
                  type="button"
                  className={closeButtonCss}
                  aria-label={t("close")}
                  onClick={state.close}
                >
                  <span aria-hidden="true">{CLOSE_SYMBOL}</span>
                </button>
              )}
            </div>
          )}
          <div
            {...(hasDescription && !hasDescriptionLine ? contentProps : undefined)}
            className={contentCss}
            data-below-header={hasTitle}
            data-close-overlay={!hasTitle && showCloseButton}
          >
            {children}
          </div>
          {(actions !== undefined || footer !== undefined || footerStart !== undefined) && (
            <div className={footerCss}>
              {footerStart !== undefined && <div className={footerStartCss}>{footerStart}</div>}
              {actions?.map(({ label, ...buttonProps }, index) => (
                <Button
                  key={index}
                  {...buttonProps}
                  size="medium"
                  className={cx(actions.length > 1 && footerStart === undefined && actionCss)}
                >
                  {label}
                </Button>
              ))}
              {footer}
            </div>
          )}
        </motion.div>
      </motion.div>
    </Overlay>
  )
}
