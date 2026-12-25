import type { LtiErrorCode, LtiProblem } from "@/generated/api/types.generated"
import { zLtiErrorCode, zLtiProblem } from "@/generated/api/zod.generated"
import { isUuid } from "@/shared-module/common/utils/fetching"
import { isWebUrl } from "@/shared-module/common/utils/validation"

const EXPLANATION_KEYS = {
  expired: "link-error-expired",
  platform_refused: "link-error-platform-refused",
  not_connected: "link-error-not-connected",
  content: "link-error-content",
  account: "link-error-account",
  invalid_request: "link-error-invalid-request",
  too_many_requests: "link-error-too-many-requests",
  internal: "link-error-internal",
} as const satisfies Record<LtiProblem, string>

export const explanationKey = (problem: LtiProblem) => EXPLANATION_KEYS[problem]

export const ACCOUNT_CONFLICT: LtiErrorCode = "account_conflict"
export const INVALID_CLAIMS: LtiErrorCode = "invalid_claims"
const LAUNCH_EXPIRED: LtiErrorCode = "launch_expired"
const EXPIRED: LtiProblem = "expired"
const INTERNAL_ERROR: LtiErrorCode = "internal_error"
const INTERNAL: LtiProblem = "internal"

export interface LaunchRefusal {
  error_code: LtiErrorCode
  problem: LtiProblem
  reference_id: string | null
}

/** For a page that was opened without its code. */
export const EXPIRED_LAUNCH: LaunchRefusal = {
  error_code: LAUNCH_EXPIRED,
  problem: EXPIRED,
  reference_id: null,
}

/** Anyone can write the URL, so only values that the backend uses are shown. */
export const refusalFromUrl = (
  error: string,
  problem: string,
  reference: string,
): LaunchRefusal => ({
  error_code: zLtiErrorCode.safeParse(error).data ?? INTERNAL_ERROR,
  problem: zLtiProblem.safeParse(problem).data ?? INTERNAL,
  reference_id: isUuid(reference) ? reference : null,
})

/** The way back of a refused launch. The backend sets the cookie, but another subdomain can too, so
 * only a web address is accepted. */
export const returnUrlFromCookie = (): string | null => {
  const value = /(?:^|; )lti_back=([^;]+)/.exec(document.cookie)?.[1]
  if (!value) {
    return null
  }
  try {
    const url = decodeURIComponent(value)
    return isWebUrl(url) ? url : null
  } catch {
    return null
  }
}
