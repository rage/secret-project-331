"use client"

import type { TFunction } from "i18next"
// The app-wide instance that initI18n configures.
import { t } from "i18next"

import { showToast, TOAST_TONE } from "@/shared-module/components/components/toast/toastQueue"

import { normalizeErrorForDisplay } from "../../errors/normalizeErrorForDisplay"
import { resolveErrorDisplayCopy } from "../../errors/resolveErrorDisplayCopy"

/** The message a toast should show for an error, resolved through the same display pipeline
 * `ErrorBanner` reads its copy from. */
export const errorNotificationMessage = (error: unknown, tErrors: TFunction<"errors">): string => {
  const copy = resolveErrorDisplayCopy(normalizeErrorForDisplay(error, tErrors), tErrors)
  return copy.message ?? copy.title
}

interface NotificationOptions {
  header?: string
  message?: string
  /** Milliseconds before the toast closes on its own. Errors close after 15 seconds unless this is set. */
  duration?: number
}

/** Shows a success toast with the default title and message unless given. Returns the toast's key. */
export const showSuccessNotification = ({
  header,
  message,
  duration,
}: NotificationOptions): string =>
  showToast({
    tone: TOAST_TONE.SUCCESS,
    title: header ?? t("default-toast-success-title"),
    description: message ?? t("default-toast-success-message"),
    timeoutMs: duration,
  })

/** Shows an error toast with the default title and message unless given. Returns the toast's key. */
export const showErrorNotification = ({ header, message, duration }: NotificationOptions): string =>
  showToast({
    tone: TOAST_TONE.ERROR,
    title: header ?? t("default-toast-error-title"),
    description: message ?? t("default-toast-error-message"),
    timeoutMs: duration,
  })
