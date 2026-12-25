import type { TFunction } from "i18next"

import type { LtiLaunchOutcome, LtiPlatformService, LtiRole } from "@/generated/api/types.generated"

const ROLE_KEYS = {
  tool: "diagnostics-role-tool",
  platform: "diagnostics-role-platform",
} as const satisfies Record<LtiRole, string>

const OUTCOME_KEYS = {
  succeeded: "diagnostics-outcome-succeeded",
  rejected: "diagnostics-outcome-rejected",
} as const satisfies Record<LtiLaunchOutcome, string>

const SERVICE_KEYS = {
  token: "diagnostics-service-token",
  line_items: "diagnostics-service-line-items",
  scores: "diagnostics-service-scores",
} as const satisfies Record<LtiPlatformService, string>

export const OUTCOMES = Object.keys(OUTCOME_KEYS) as LtiLaunchOutcome[]

export const roleLabel = (t: TFunction<"lti">, role: LtiRole) => t(ROLE_KEYS[role])
export const outcomeLabel = (t: TFunction<"lti">, outcome: LtiLaunchOutcome) =>
  t(OUTCOME_KEYS[outcome])
export const serviceLabel = (t: TFunction<"lti">, service: LtiPlatformService) =>
  t(SERVICE_KEYS[service])
