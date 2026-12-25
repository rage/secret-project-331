"use client"

import { skipToken, useQuery } from "@tanstack/react-query"

import { getLtiSignUpPrefill } from "@/generated/api/sdk.generated"
import { ltiContinueCode } from "@/shared-module/common/utils/ltiRoutes"
import { validateReturnToRouteOrDefault } from "@/shared-module/common/utils/redirectBackAfterLoginOrSignup"

import { useLtiEnabled } from "./useLtiEnabled"

/** What the platform sent about a learner who signs up on the way from it. Suggestions only. */
export function useLtiSignUpPrefill(returnTo: string | undefined) {
  const launchCode = ltiContinueCode(validateReturnToRouteOrDefault(returnTo, "/"))
  const { isEnabled } = useLtiEnabled({ isNeeded: launchCode !== null })
  const code = isEnabled ? launchCode : null
  const { data } = useQuery({
    queryKey: ["lti-sign-up-prefill", code],
    queryFn: code ? () => getLtiSignUpPrefill({ body: { code } }) : skipToken,
    staleTime: Infinity,
    // The name and email are not kept after the form is left.
    gcTime: 0,
    // The form works without it.
    retry: false,
  })
  return { isFromPlatform: code !== null, prefill: data }
}
