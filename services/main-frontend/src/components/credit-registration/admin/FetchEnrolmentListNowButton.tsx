"use client"

import { useIsMutating, useQueryClient } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import {
  getAccountLinkingStatsQueryKey,
  getCreditRegistrationAttentionItemsQueryKey,
} from "@/generated/api/@tanstack/react-query.generated"
import { adminRequestEnrolmentListFetch } from "@/generated/api/sdk.generated"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { Button, useDialog } from "@/shared-module/components"

import { BUTTON_TERTIARY, CREDIT_REGISTRATION_NS } from "../constants"

const FETCH_NOW_MUTATION = "fetch-enrolment-list-now"

/**
 * Asks to confirm, then brings one course code's enrolment list forward to its next fetch slot.
 * `run` is the whole flow, for a trigger other than `FetchEnrolmentListNowButton`. `isPending`
 * covers every trigger for the code, including one that mounts while a fetch is underway.
 */
export const useFetchEnrolmentListNow = (courseCode: string) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const queryClient = useQueryClient()
  const { confirm } = useDialog()
  const mutationKey = [FETCH_NOW_MUTATION, courseCode]
  const mutation = useToastMutation(
    () => adminRequestEnrolmentListFetch({ body: { course_code: courseCode } }),
    { notify: true, method: "POST" },
    {
      mutationKey,
      onSuccess: () =>
        void Promise.all([
          queryClient.invalidateQueries({ queryKey: getAccountLinkingStatsQueryKey() }),
          queryClient.invalidateQueries({
            queryKey: getCreditRegistrationAttentionItemsQueryKey(),
          }),
        ]),
    },
  )
  const run = async () => {
    const confirmed = await confirm({
      message: t("credit-registration-admin-fetch-now-confirm", { code: courseCode }),
      confirmLabel: t("button-text-fetch-enrolment-list-now"),
    })
    if (confirmed) {
      mutation.mutate()
    }
  }
  const isPending = useIsMutating({ mutationKey }) > 0
  return { run, isPending }
}

/** Brings one course code's enrolment list forward to its next fetch slot, after a confirmation. */
const FetchEnrolmentListNowButton: React.FC<{ courseCode: string }> = ({ courseCode }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const { run, isPending } = useFetchEnrolmentListNow(courseCode)
  return (
    <Button
      variant={BUTTON_TERTIARY}
      size="medium"
      isLoading={isPending}
      aria-label={t("credit-registration-admin-fetch-enrolment-list-of", { code: courseCode })}
      onClick={() => void run()}
    >
      {t("button-text-fetch-enrolment-list-now")}
    </Button>
  )
}

export default FetchEnrolmentListNowButton
