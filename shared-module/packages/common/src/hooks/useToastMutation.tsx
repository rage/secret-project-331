"use client"

import type {
  MutationFunction,
  MutationFunctionContext,
  UseMutationOptions,
  UseMutationResult,
} from "@tanstack/react-query"
import { useMutation } from "@tanstack/react-query"
import { useTranslation } from "react-i18next"

import {
  dismissAllToasts,
  showToast,
  TOAST_TONE,
} from "@/shared-module/components/components/toast/toastQueue"

import { errorNotificationMessage } from "../components/Notifications/notificationHelpers"
import { isAppApiError } from "../errors/AppApiError"
import useSetShowStuffInfinitelyInSystemTestScreenshots from "./useShowToastInfinitely"

interface EnableNotifications {
  notify: true
  method: "POST" | "PUT" | "PATCH" | "DELETE"
  /** Whether the result toast has a close button. Defaults to `true`; an error always has one. */
  dismissable?: boolean
  loadingText?: string
  successHeader?: string
  successMessage?: string
  errorHeader?: string
  errorMessage?: string
  /** `duration`: milliseconds before the result toast closes itself. Errors stay unless it is set. */
  toastOptions?: { duration?: number }
  /** Errors for which no error toast is shown because the caller handles them itself. */
  isErrorHandledByCaller?: (error: unknown) => boolean
}

interface DisableNotifications {
  notify: false
}

type NotificationOptions = EnableNotifications | DisableNotifications

/**
 * `useMutation` that reports its progress in toasts: a loading toast while it runs, then a
 * success or an error toast. Every toast already on screen is closed when the mutation starts
 * and when it settles.
 */
export default function useToastMutation<
  TData = unknown,
  TError = unknown,
  TVariables = void,
  TContext = unknown,
>(
  mutationFn: MutationFunction<TData, TVariables>,
  notificationOptions: NotificationOptions,
  mutationOptions: Omit<UseMutationOptions<TData, TError, TVariables, TContext>, "mutationFn"> = {},
): UseMutationResult<TData, TError, TVariables, TContext> {
  // Keys the errors namespace lacks fall back to the service's and the shared one.
  const { t } = useTranslation("errors")
  const showToastInfinitely = useSetShowStuffInfinitelyInSystemTestScreenshots()

  const resultTimeoutMs = (options: EnableNotifications): number | null | undefined =>
    showToastInfinitely ? null : options.toastOptions?.duration

  const mutation = useMutation({
    mutationFn,
    ...mutationOptions,
    onMutate: (variables: TVariables, context: MutationFunctionContext) => {
      if (notificationOptions.notify) {
        dismissAllToasts()
        showToast({
          tone: TOAST_TONE.LOADING,
          title: notificationOptions.loadingText ?? t("default-toast-loading-message"),
        })
      }
      if (mutationOptions?.onMutate) {
        return mutationOptions.onMutate(variables, context)
      }
      return undefined as TContext
    },
    onSuccess: (data: TData, variables: TVariables, context, meta) => {
      if (notificationOptions.notify) {
        dismissAllToasts()
        const isDelete = notificationOptions.method === "DELETE"
        showToast({
          tone: TOAST_TONE.SUCCESS,
          title:
            notificationOptions.successHeader ??
            t(isDelete ? "default-toast-delete-title" : "default-toast-success-title"),
          description:
            notificationOptions.successMessage ??
            t(isDelete ? "default-toast-delete-message" : "default-toast-success-message"),
          timeoutMs: resultTimeoutMs(notificationOptions),
          isDismissable: notificationOptions.dismissable,
        })
      }
      if (mutationOptions?.onSuccess) {
        mutationOptions.onSuccess(data, variables, context, meta)
      }
    },
    onError: (error: TError, variables: TVariables, context, meta) => {
      console.groupCollapsed(`Mutation resulted in an error.`)
      console.warn(`Error: ${error}`)
      console.warn(error)
      console.groupEnd()
      if (notificationOptions.notify) {
        dismissAllToasts()
      }
      if (notificationOptions.notify && !notificationOptions.isErrorHandledByCaller?.(error)) {
        let errorMessage = notificationOptions.errorMessage
        if (!errorMessage) {
          errorMessage = errorNotificationMessage(error, t)
        }
        if (!errorMessage && isAppApiError(error)) {
          errorMessage = error.userMessage ?? error.message
        }
        if (!errorMessage || errorMessage === "") {
          errorMessage = (error as Error).message
        }
        showToast({
          tone: TOAST_TONE.ERROR,
          title: notificationOptions.errorHeader ?? t("default-toast-error-title"),
          description: errorMessage || t("default-toast-error-message"),
          timeoutMs: resultTimeoutMs(notificationOptions),
        })
      }
      if (mutationOptions?.onError) {
        mutationOptions.onError(error, variables, context, meta)
      }
    },
  })
  return mutation
}
