import { ToastQueue } from "@react-stately/toast"

/**
 * - `success` and `info` are read politely and close on their own.
 * - `error` interrupts the screen reader and closes on its own after a longer time.
 * - `loading` reports work in progress; the caller closes it when the work settles.
 */
export type ToastTone = "success" | "info" | "error" | "loading"

/** `ToastTone` values by name. */
export const TOAST_TONE = {
  SUCCESS: "success",
  INFO: "info",
  ERROR: "error",
  LOADING: "loading",
} as const satisfies Record<string, ToastTone>

/** What one queued toast shows. */
export interface ToastContent {
  tone: ToastTone
  title: string
  description: string | undefined
  isDismissable: boolean
}

export interface ShowToastOptions {
  /** Defaults to `info`. */
  tone?: ToastTone
  title: string
  description?: string | undefined
  /**
   * Milliseconds until the toast closes on its own; `null` keeps it until it is closed. The clock
   * stops while the pointer or keyboard focus is on the toasts. Defaults to 5000 for `success`
   * and `info`, 15000 for `error` and `null` for `loading`. Values under 5000 are raised to 5000.
   */
  timeoutMs?: number | null | undefined
  /**
   * Whether the toast has a close button. Defaults to `true`, except for `loading`. A toast that
   * never times out always has one, unless it is `loading`.
   */
  isDismissable?: boolean | undefined
  onClose?: () => void
}

/** Shortest time a toast may stay before closing itself, so it can be read (WCAG 2.2.1). */
export const MIN_TOAST_TIMEOUT_MS = 5000

const ERROR_TIMEOUT_MS = 15000

const DEFAULT_TIMEOUT_MS: Record<ToastTone, number | null> = {
  success: MIN_TOAST_TIMEOUT_MS,
  info: MIN_TOAST_TIMEOUT_MS,
  error: ERROR_TIMEOUT_MS,
  loading: null,
}

const MAX_VISIBLE_TOASTS = 3

/** The queue `ToastRegion` renders. Prefer `showToast` and `dismissToast` to using it directly. */
export const toastQueue = new ToastQueue<ToastContent>({ maxVisibleToasts: MAX_VISIBLE_TOASTS })

/**
 * Shows a toast in the mounted `ToastRegion` and returns its key for `dismissToast`. Works from
 * anywhere, outside React too; without a mounted region nothing is shown.
 */
export function showToast({
  tone = "info",
  title,
  description,
  timeoutMs,
  isDismissable,
  onClose,
}: ShowToastOptions): string {
  const timeout = timeoutMs === undefined ? DEFAULT_TIMEOUT_MS[tone] : timeoutMs
  const isLoading = tone === "loading"
  return toastQueue.add(
    {
      tone,
      title,
      description,
      isDismissable: isLoading
        ? isDismissable === true
        : timeout === null || isDismissable !== false,
    },
    {
      ...(timeout !== null ? { timeout: Math.max(timeout, MIN_TOAST_TIMEOUT_MS) } : {}),
      ...(onClose ? { onClose } : {}),
    },
  )
}

/** Closes the toast `showToast` returned `key` for. Does nothing if it is already closed. */
export function dismissToast(key: string): void {
  toastQueue.close(key)
}

/** Closes every toast, shown or still waiting. */
export function dismissAllToasts(): void {
  toastQueue.clear()
}
