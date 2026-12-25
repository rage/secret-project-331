import { expect, test } from "@playwright/test"
import { createLocalJWKSet, jwtVerify } from "jose"

import { ADMIN_STORAGE_STATE } from "../../../utils/fixtures"
import { LTI_CLAIM, PLATFORM_URL, playTool } from "../../../utils/lti/browserTool"

const BASE_URL = "http://project-331.local"
// Seeded in seed_lti/platform.rs.
const TOOL_ID = "171a0000-0000-4a5e-9e6e-c0de00c00001"
const CLIENT_ID = "browser-tool"

test.describe("Test launch of an external tool", () => {
  test.use({ storageState: ADMIN_STORAGE_STATE })

  test("an admin reaches the tool with a signed id_token without personal data", async ({
    page,
  }) => {
    const received = await playTool(page)
    const authMethods: string[] = []
    page.on("request", (request) => {
      if (request.url().startsWith(`${PLATFORM_URL}/auth`)) {
        authMethods.push(request.method())
      }
    })

    await page.goto(`${PLATFORM_URL}/launch/test/${TOOL_ID}`)
    await expect(page.getByRole("heading", { name: "Launched the tool" })).toBeVisible()

    // The redirect from the tool's site has no session cookie, so the request is posted once more.
    expect(authMethods).toStrictEqual(["GET", "POST"])
    expect(received.login?.get("iss")).toBe(BASE_URL)
    expect(received.login?.get("lti_deployment_id")).toBe(TOOL_ID)
    expect(received.launch?.get("state")).toBe("system-test-state")

    const jwks = await (await page.request.get(`${PLATFORM_URL}/jwks.json`)).json()
    const { payload } = await jwtVerify(
      received.launch?.get("id_token") ?? "",
      createLocalJWKSet(jwks),
      { issuer: BASE_URL, audience: CLIENT_ID },
    )
    expect(payload.nonce).toBe("system-test-nonce")
    expect(payload.sub).toBe(received.login?.get("login_hint"))
    expect(payload[`${LTI_CLAIM}/message_type`]).toBe("LtiResourceLinkRequest")
    expect(payload[`${LTI_CLAIM}/deployment_id`]).toBe(TOOL_ID)
    expect(payload[`${LTI_CLAIM}/custom`]).toStrictEqual({ user: payload.sub })
    for (const claim of ["name", "given_name", "family_name", "email"]) {
      expect(payload).not.toHaveProperty(claim)
    }
  })

  test("nothing is sent to an address that is not registered", async ({ page }) => {
    const received = await playTool(page, { redirectUri: "http://lti-tool.test/elsewhere" })
    await page.goto(`${PLATFORM_URL}/launch/test/${TOOL_ID}`)
    await expect(page.getByText("redirect_uri_mismatch")).toBeVisible()
    expect(received.launch).toBeUndefined()
  })
})

test("a signed-out visitor cannot start a test launch", async ({ request }) => {
  const response = await request.get(`${PLATFORM_URL}/launch/test/${TOOL_ID}`)
  expect(response.status()).toBe(401)
})
