// Links no account: nobody signs in, so no launch gets past the continue page.

import { expect, test } from "@playwright/test"

import {
  MOCK_PLATFORM_CLIENT_ID,
  MOCK_PLATFORM_ISSUER,
  MOCK_PLATFORM_JWKS_CLIENT_ID,
  type MockLaunchFault,
  mockLaunchUrl,
  newMockPlatformSession,
  replayLastMockLaunch,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"

// Seeded by `seed_lti/entry.rs`.
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000a002"
const TARGET = `exam:${EXAM_ID}`
const LOGIN_URL = "http://project-331.local/api/v0/lti/tool/login"
const CONTINUE_PAGE = /\/lti\/continue\?code=/

test.describe("Opening an exam from a platform without being signed in", () => {
  for (const loginMethod of ["get", "post"] as const) {
    test(`A valid launch reaches the continue page, login by ${loginMethod}`, async ({ page }) => {
      const session = newMockPlatformSession()
      await startMockLaunch(page, session, {
        sub: `launch-${session}`,
        target: TARGET,
        loginMethod,
      })
      await page.waitForURL(CONTINUE_PAGE)

      await test.step("The same message cannot be used twice", async () => {
        const answer = await replayLastMockLaunch(page, session)
        expect(answer.status()).toBe(400)
        expect(await answer.text()).toContain("<code>state_missing</code>")
      })
    })
  }

  test("A platform with a key set URL can open the exam", async ({ page }) => {
    const session = newMockPlatformSession()
    await startMockLaunch(page, session, {
      sub: `launch-${session}`,
      target: TARGET,
      clientId: MOCK_PLATFORM_JWKS_CLIENT_ID,
    })
    await page.waitForURL(CONTINUE_PAGE)
  })

  const refusals: { fault: MockLaunchFault; code: string }[] = [
    { fault: "bad_signature", code: "bad_signature" },
    { fault: "expired", code: "token_expired" },
  ]
  for (const { fault, code } of refusals) {
    test(`A launch with the fault ${fault} is refused`, async ({ page }) => {
      const session = newMockPlatformSession()
      await startMockLaunch(page, session, {
        sub: `launch-${session}`,
        target: TARGET,
        clientId: MOCK_PLATFORM_JWKS_CLIENT_ID,
        fault,
      })
      await expect(page.getByRole("heading", { name: "could not be opened" })).toBeVisible()
      await expect(page.getByText(code, { exact: true })).toBeVisible()
      await expect(page.getByText("Reference")).toBeVisible()
    })
  }

  test("A platform that is not registered is refused", async ({ page }) => {
    const query = new URLSearchParams({
      iss: MOCK_PLATFORM_ISSUER,
      client_id: `not-${MOCK_PLATFORM_CLIENT_ID}`,
      login_hint: "1",
    })
    await page.goto(`${LOGIN_URL}?${query.toString()}`)
    await expect(page.getByText("unknown_registration", { exact: true })).toBeVisible()
  })

  test("A framed launch continues in a new window", async ({ page, context }) => {
    const session = newMockPlatformSession()
    const url = mockLaunchUrl(session, { sub: `launch-${session}`, target: TARGET })
    // Any page of ours that may hold a frame.
    await page.goto(LOGIN_URL)
    await page.evaluate((src) => {
      const frame = document.createElement("iframe")
      frame.src = src
      document.body.replaceChildren(frame)
    }, url)
    const newWindow = context.waitForEvent("page")
    await page.frameLocator("iframe").getByRole("button", { name: "Open in a new window" }).click()
    await (await newWindow).waitForURL(CONTINUE_PAGE)
  })
})
