import { expect, test } from "@playwright/test"
import { decodeJwt } from "jose"

import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { signUp } from "@/utils/flows/signup.flow"
import { playTool } from "@/utils/lti/browserTool"

// Seeded in seed_lti/platform.rs. The tool may have names and email addresses.
const PAGE_PATH = "/org/lti/courses/lti-tools/tools"

test("a learner sees what a tool receives before it opens", async ({ page }) => {
  // A new account each time, because the notice shows only once.
  const email = `tool-notice-${Date.now()}@example.com`
  await signUp(page, {
    firstName: "Notice",
    lastName: "Reader",
    email,
    password: "tool-notice-reader",
    returnTo: PAGE_PATH,
  })
  await selectCourseInstanceIfPrompted(page)
  const received = await playTool(page)
  const frame = page.frameLocator('iframe[title="Embedded tool"]')

  await test.step("the notice comes before the tool and leaving it records nothing", async () => {
    for (let visit = 0; visit < 2; visit++) {
      await page.goto(`http://project-331.local${PAGE_PATH}`)
      await page.getByRole("button", { name: "Open Embedded tool" }).click()
      await expect(
        frame.getByRole("heading", { name: "Before you open Browser test tool" }),
      ).toBeVisible()
    }
    await expect(frame.getByText("your email address")).toBeVisible()
    expect(received.login).toBeUndefined()
  })

  await test.step("continuing opens the tool in the frame", async () => {
    await frame.getByRole("button", { name: "Continue" }).click()
    await expect(frame.getByRole("heading", { name: "Launched the tool" })).toBeVisible()
    const claims = decodeJwt(received.launch?.get("id_token") ?? "")
    expect(claims).toMatchObject({ name: "Notice Reader", email })
  })

  await test.step("the second launch goes straight to the tool", async () => {
    await page.goto(`http://project-331.local${PAGE_PATH}`)
    await page.getByRole("button", { name: "Open Embedded tool" }).click()
    await expect(frame.getByRole("heading", { name: "Launched the tool" })).toBeVisible()
  })
})

test("a guest reads what a tool receives", async ({ page, context }) => {
  await page.goto(`http://project-331.local${PAGE_PATH}`)
  const [notice] = await Promise.all([
    context.waitForEvent("page"),
    page.getByRole("link", { name: "What this tool receives" }).first().click(),
  ])
  await expect(
    notice.getByRole("heading", { name: "Before you open Browser test tool" }),
  ).toBeVisible()
  await expect(notice.getByText("your name", { exact: true })).toBeVisible()
  await expect(notice.getByRole("button", { name: "Continue" })).toBeHidden()
})
