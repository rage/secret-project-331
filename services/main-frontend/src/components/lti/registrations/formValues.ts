import type {
  LtiPlatformDraftPayload,
  LtiPlatformRegistration,
  LtiRegistrationState,
  LtiToolRegistration,
  NewLtiPlatformRegistration,
  NewLtiToolRegistration,
} from "@/generated/api/types.generated"
import {
  formatCustomParameters,
  parseCustomParameters,
} from "@/shared-module/common/utils/ltiCustomParameters"

export interface KeyFormValues {
  jwks_url: string
  public_key_pem: string
}

export interface PlatformFormValues extends KeyFormValues {
  name: string
  issuer: string
  client_id: string
  auth_login_url: string
  auth_token_url: string
  token_audience: string
  /** One per line. */
  extra_origins: string
}

export interface ToolFormValues extends KeyFormValues {
  name: string
  login_url: string
  target_link_uri: string
  deep_linking_url: string
  /** One per line. */
  redirect_uris: string
  share_name: boolean
  share_email: boolean
  allow_media_capture: boolean
  /** Checked scopes, keyed by `scopeKey`. */
  scopes: Record<string, boolean>
  /** One `name=value` per line. */
  custom_parameters: string
  operator_name: string
  privacy_policy_url: string
}

/** A scope URL as a form field name, where dots and slashes would nest. */
export function scopeKey(scope: string): string {
  return scope.replaceAll(/[^a-z]/gi, "_")
}

export function splitLines(value: string): string[] {
  return value
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "")
}

/** Whether exactly one of the key set URL and the pasted key is filled in. */
export function hasExactlyOneKey(values: KeyFormValues): boolean {
  return (values.jwks_url.trim() === "") !== (values.public_key_pem.trim() === "")
}

export function platformToForm(platform?: LtiPlatformRegistration): PlatformFormValues {
  return {
    name: platform?.name ?? "",
    issuer: platform?.issuer ?? "",
    client_id: platform?.client_id ?? "",
    auth_login_url: platform?.auth_login_url ?? "",
    auth_token_url: platform?.auth_token_url ?? "",
    token_audience: platform?.token_audience ?? "",
    jwks_url: platform?.jwks_url ?? "",
    public_key_pem: platform?.public_key_pem ?? "",
    extra_origins: platform?.extra_origins.join("\n") ?? "",
  }
}

/** The API trims the values and takes an empty one as none. */
export function platformToPayload(values: PlatformFormValues): NewLtiPlatformRegistration {
  return { ...values, extra_origins: splitLines(values.extra_origins) }
}

export function platformToDraft(values: PlatformFormValues): LtiPlatformDraftPayload {
  return { name: values.name, extra_origins: splitLines(values.extra_origins) }
}

/** `scopes` are all those shown, so that unticking a box gives back the initial values. */
export function toolToForm(scopes: string[], tool?: LtiToolRegistration): ToolFormValues {
  return {
    name: tool?.name ?? "",
    login_url: tool?.login_url ?? "",
    target_link_uri: tool?.target_link_uri ?? "",
    deep_linking_url: tool?.deep_linking_url ?? "",
    redirect_uris: tool?.redirect_uris.join("\n") ?? "",
    jwks_url: tool?.jwks_url ?? "",
    public_key_pem: tool?.public_key_pem ?? "",
    share_name: tool?.share_name ?? false,
    share_email: tool?.share_email ?? false,
    allow_media_capture: tool?.allow_media_capture ?? false,
    scopes: Object.fromEntries(
      scopes.map((scope) => [scopeKey(scope), tool?.allowed_scopes.includes(scope) ?? false]),
    ),
    custom_parameters: formatCustomParameters(
      (tool?.custom_parameters ?? {}) as Record<string, string>,
    ),
    operator_name: tool?.operator_name ?? "",
    privacy_policy_url: tool?.privacy_policy_url ?? "",
  }
}

/** The API trims the values and takes an empty one as none. */
export function toolToPayload(
  { scopes: checked, ...values }: ToolFormValues,
  scopes: string[],
): NewLtiToolRegistration {
  return {
    ...values,
    redirect_uris: splitLines(values.redirect_uris),
    allowed_scopes: scopes.filter((scope) => checked[scopeKey(scope)]),
    custom_parameters: parseCustomParameters(values.custom_parameters) ?? {},
  }
}

export type PlatformStatus = LtiRegistrationState | "waiting_for_platform" | "waiting_for_approval"

/** A pending registration waits first for its platform, then for an admin. */
export function platformStatus(platform: LtiPlatformRegistration): PlatformStatus {
  if (platform.state !== "pending") {
    return platform.state
  }
  return platform.issuer ? "waiting_for_approval" : "waiting_for_platform"
}

/** What the API makes of an allowed address. */
function originOf(address: string): string {
  try {
    return new URL(address).origin
  } catch {
    return address
  }
}

/** The other addresses that `after` allows and `before` did not. */
export function addedOrigins(before: string[], after: string[]): string[] {
  const known = new Set(before.map((address) => originOf(address)))
  return after.filter((address) => !known.has(originOf(address)))
}
