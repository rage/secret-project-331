/**
 * Client for the mock LTI platform (`/api/v0/mock-lti-platform`), a stand-in for a platform that launches
 * this app and receives its scores.
 *
 * Hand-written like `mockMoocfi.ts`: the mock's DTOs are not exported to the generated bindings. The
 * routes, launch parameters and faults are documented in the backend's `mock_lti_platform/mod.rs`.
 *
 * - Everything belongs to a session. Take a new one per test with `newMockPlatformSession`, and tests
 *   running side by side do not see each other's line items, scores or faults.
 * - An account is linked per `clientId` and `sub`, not per session, so use a `sub` of your own too.
 */

import { randomUUID } from "node:crypto"

import type { APIRequestContext, APIResponse, Page } from "@playwright/test"

import { getJson, ORIGIN } from "../creditRegistration"

export const MOCK_LTI_PLATFORM_URL = `${ORIGIN}/api/v0/mock-lti-platform`

/** Must match the constants in the backend's `mock_lti_platform/mod.rs`. */
export const MOCK_PLATFORM_ISSUER = "https://mock-lti-platform.test"
/** The registration with a pasted PEM, which accepts any `kid`. */
export const MOCK_PLATFORM_CLIENT_ID = "mock-lti-platform-client"
/** The registration with a key set URL. */
export const MOCK_PLATFORM_JWKS_CLIENT_ID = "mock-lti-platform-jwks-client"
/** For faults that repeat: five in a row pause the registration's scores in every test. */
export const MOCK_PLATFORM_FAILING_CLIENT_ID = "mock-lti-platform-failing-client"

/** Must match the constants in the backend's `seed_lti/grades.rs`. */
export const MOCK_PLATFORM_REGISTRATION_ID = "171a0b01-0000-4a5e-9e6e-c0de00000000"
export const MOCK_PLATFORM_FAILING_REGISTRATION_ID = "171a0b04-0000-4a5e-9e6e-c0de00000000"

/** What is wrong with the `id_token`. */
export type MockLaunchFault = "bad_signature" | "expired"

export interface MockLaunchOptions {
  /** The user on the platform. Without it the launch is anonymous. */
  sub?: string
  /** Such as `exam:<exam id>`. */
  target?: string
  fault?: MockLaunchFault
  /** `MOCK_PLATFORM_CLIENT_ID` by default. */
  clientId?: string
  /** Bare names such as `Instructor`, or full URIs. `Learner` by default. */
  roles?: string[]
  messageType?: "LtiResourceLinkRequest" | "LtiDeepLinkingRequest"
  /** One per session by default. */
  resourceLinkId?: string
  resourceLinkTitle?: string
  /** One per session by default. */
  contextId?: string
  contextTitle?: string
  name?: string
  givenName?: string
  familyName?: string
  email?: string
  returnUrl?: string
  loginMethod?: "get" | "post"
}

/** How a service misbehaves. Without a `status` it answers normally, after the delay. */
export interface MockServiceFault {
  status?: number
  retry_after_seconds?: number
  delay_ms?: number
  /** How many requests it affects; every one if absent. */
  times?: number
}

export type MockPlatformService = "line_items" | "scores"

/** One score POST, refused ones included. */
export interface MockScoreRequest {
  received_at: string
  line_item: string
  resource_link_id: string | null
  /** The body as received; `null` if it was not JSON. */
  score: {
    userId: string
    scoreGiven?: number
    scoreMaximum?: number
    activityProgress: string
    gradingProgress: string
    timestamp: string
    comment?: string
  } | null
  status: number
}

/** The form the mock last posted to our launch endpoint. */
export interface MockSentLaunch {
  client_id: string
  redirect_uri: string
  id_token: string
  state: string
}

/** The claims of an `LtiDeepLinkingResponse` that the mock verified. */
export interface MockDeepLinkingResponse {
  iss: string
  aud: string | string[]
  "https://purl.imsglobal.org/spec/lti-dl/claim/content_items"?: {
    type: string
    url?: string
    title?: string
    text?: string
    custom?: Record<string, string>
    lineItem?: { label?: string; scoreMaximum: number; resourceId?: string; tag?: string }
    [property: string]: unknown
  }[]
  [claim: string]: unknown
}

export const newMockPlatformSession = (): string => randomUUID()

const sessionUrl = (session: string): string =>
  `${MOCK_LTI_PLATFORM_URL}/control/sessions/${session}`

const expectOk = async (response: APIResponse, what: string): Promise<void> => {
  if (!response.ok()) {
    throw new Error(
      `${what} answered ${response.status()}: ${await response.text()}. Is LTI_ENABLED on?`,
    )
  }
}

/** The page that starts the launch, for a spec that opens it in a frame or a new tab. */
export const mockLaunchUrl = (session: string, options: MockLaunchOptions): string => {
  const parameters = {
    session,
    sub: options.sub,
    target: options.target,
    fault: options.fault,
    client_id: options.clientId,
    roles: options.roles?.join(","),
    message_type: options.messageType,
    resource_link_id: options.resourceLinkId,
    resource_link_title: options.resourceLinkTitle,
    context_id: options.contextId,
    context_title: options.contextTitle,
    name: options.name,
    given_name: options.givenName,
    family_name: options.familyName,
    email: options.email,
    return_url: options.returnUrl,
    login_method: options.loginMethod,
  }
  const query = new URLSearchParams()
  for (const [name, value] of Object.entries(parameters)) {
    if (value !== undefined) {
      query.set(name, String(value))
    }
  }
  return `${MOCK_LTI_PLATFORM_URL}/launch?${query.toString()}`
}

/** Opens a link of the mock platform. The browser ends up where our launch endpoint sends it. */
export const startMockLaunch = async (
  page: Page,
  session: string,
  options: MockLaunchOptions,
): Promise<void> => {
  await page.goto(mockLaunchUrl(session, options))
}

/**
 * Opens the tool to pick content, as an instructor by default. The mock's page after the pick has the
 * heading "Content received"; read what was picked with `getMockDeepLinkingResponses`.
 */
export const startMockDeepLinking = async (
  page: Page,
  session: string,
  options: Omit<MockLaunchOptions, "messageType">,
): Promise<void> => {
  await startMockLaunch(page, session, {
    roles: ["Instructor"],
    ...options,
    messageType: "LtiDeepLinkingRequest",
  })
}

/** The claims of every deep linking response the mock accepted in the session, oldest first. */
export const getMockDeepLinkingResponses = (
  request: APIRequestContext,
  session: string,
): Promise<MockDeepLinkingResponse[]> =>
  getJson(request, `${sessionUrl(session)}/deep-linking-responses`)

export const getLastMockLaunch = (
  request: APIRequestContext,
  session: string,
): Promise<MockSentLaunch> => getJson(request, `${sessionUrl(session)}/last-launch`)

/** Posts the session's last `id_token` and `state` again with the page's cookies. */
export const replayLastMockLaunch = async (page: Page, session: string): Promise<APIResponse> => {
  const { redirect_uri, id_token, state } = await getLastMockLaunch(page.request, session)
  return page.request.post(redirect_uri, { form: { id_token, state }, maxRedirects: 0 })
}

/** Every score POST of the session, oldest first. */
export const getMockScoreRequests = (
  request: APIRequestContext,
  session: string,
): Promise<MockScoreRequest[]> => getJson(request, `${sessionUrl(session)}/scores`)

/** The scores the mock accepted, oldest first, of one user if `sub` is given. */
export const getAcceptedMockScores = async (
  request: APIRequestContext,
  session: string,
  sub?: string,
): Promise<MockScoreRequest[]> => {
  const requests = await getMockScoreRequests(request, session)
  return requests.filter(
    ({ status, score }) => status === 204 && (sub === undefined || score?.userId === sub),
  )
}

/** Replaces the service's fault; an empty object clears it. */
export const setMockServiceFault = async (
  request: APIRequestContext,
  session: string,
  service: MockPlatformService,
  fault: MockServiceFault,
): Promise<void> => {
  await expectOk(
    await request.put(`${sessionUrl(session)}/faults/${service}`, { data: fault }),
    "Setting a mock LTI service fault",
  )
}
