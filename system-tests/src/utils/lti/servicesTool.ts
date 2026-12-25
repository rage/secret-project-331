import { randomUUID } from "node:crypto"
import { readFile } from "node:fs/promises"
import path from "node:path"

import { type APIRequestContext, type APIResponse, expect } from "@playwright/test"
import { importPKCS8, SignJWT } from "jose"

import { PLATFORM_URL } from "./browserTool"

const TOKEN_URL = `${PLATFORM_URL}/token`
/** Everything a tool may do with its line items. */
export const AGS_SCOPES = [
  "https://purl.imsglobal.org/spec/lti-ags/scope/lineitem.readonly",
  "https://purl.imsglobal.org/spec/lti-ags/scope/score",
].join(" ")
/** The tool's id for the first learner of the seeded course "LTI services", who has opened its exercises. */
export const LEARNER_SUB = "171d0000-0000-4a5e-9e6e-c0de00000401"
const CLIENT_ID = "lti-services-tool"
// The seeded tool has the public half of this development key.
const PRIVATE_KEY_PATH = path.join(
  __dirname,
  "../../../../services/headless-lms/base/src/lti_development_private_key.pem",
)

/** A client assertion of the seeded services tool. */
async function signAssertion(): Promise<string> {
  const key = await importPKCS8(await readFile(PRIVATE_KEY_PATH, "utf8"), "RS256")
  return await new SignJWT({})
    .setProtectedHeader({ alg: "RS256", kid: "services-tool" })
    .setIssuer(CLIENT_ID)
    .setSubject(CLIENT_ID)
    .setAudience(TOKEN_URL)
    .setIssuedAt()
    .setExpirationTime("1m")
    .setJti(randomUUID())
    .sign(key)
}

/** The header that authorizes the seeded services tool for `scope`. */
export async function authorizeTool(
  request: APIRequestContext,
  scope: string,
): Promise<Record<string, string>> {
  const response = await request.post(TOKEN_URL, {
    form: {
      grant_type: "client_credentials",
      client_assertion_type: "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
      client_assertion: await signAssertion(),
      scope,
    },
  })
  const { access_token: accessToken } = await response.json()
  return { Authorization: `Bearer ${accessToken}` }
}

/** The URL of the line item that belongs to a resource link. */
export async function lineItemOfLink(
  request: APIRequestContext,
  headers: Record<string, string>,
  lineItemsUrl: string,
  link: string,
): Promise<string> {
  const response = await request.get(lineItemsUrl, {
    headers,
    params: { resource_link_id: link },
  })
  expect(response.status()).toBe(200)
  const lineItems: [{ id: string; resourceLinkId: string }] = await response.json()
  expect(lineItems.map((lineItem) => lineItem.resourceLinkId)).toStrictEqual([link])
  return lineItems[0].id
}

/** Sends a final score out of 100, dated now. */
export async function postScore(
  request: APIRequestContext,
  headers: Record<string, string>,
  lineItem: string,
  userId: string,
  scoreGiven: number,
): Promise<APIResponse> {
  return await request.post(`${lineItem}/scores`, {
    headers: { ...headers, "Content-Type": "application/vnd.ims.lis.v1.score+json" },
    data: JSON.stringify({
      userId,
      scoreGiven,
      scoreMaximum: 100,
      activityProgress: "Completed",
      gradingProgress: "FullyGraded",
      timestamp: new Date().toISOString(),
    }),
  })
}
