import { expect, test } from "@playwright/test"
import { decodeJwt } from "jose"

import { Select } from "@/utils/components/Select"
import { ADMIN_STORAGE_STATE } from "@/utils/fixtures"
import {
  LTI_CLAIM,
  PLATFORM_URL,
  playTool,
  signAsTool,
  TOOLS_COURSE_ID,
} from "@/utils/lti/browserTool"
import { continuePastToolNotice } from "@/utils/lti/toolNotice"
import { openCoursePageInEditor } from "@/utils/manageCoursePages"

const DL_CLAIM = "https://purl.imsglobal.org/spec/lti-dl/claim"

/** A picker in which the teacher selects two simulations with one button. */
async function pickerPage(idToken: string): Promise<string> {
  const request = decodeJwt(idToken)
  const settings = request[`${DL_CLAIM}/deep_linking_settings`] as Record<string, unknown>
  const response = await signAsTool({
    iss: request.aud,
    aud: request.iss,
    nonce: crypto.randomUUID(),
    [`${LTI_CLAIM}/message_type`]: "LtiDeepLinkingResponse",
    [`${LTI_CLAIM}/version`]: "1.3.0",
    [`${LTI_CLAIM}/deployment_id`]: request[`${LTI_CLAIM}/deployment_id`],
    [`${DL_CLAIM}/data`]: settings.data,
    [`${DL_CLAIM}/content_items`]: ["Pendulum", "Orbit"].map((title) => ({
      type: "ltiResourceLink",
      title,
      url: `http://lti-tool.test/${title.toLowerCase()}`,
    })),
  })
  return `<form method="post" action="${String(settings.deep_link_return_url)}">
    <input type="hidden" name="JWT" value="${response}">
    <button>Use two simulations</button>
  </form>`
}

test.describe("Selecting content in a tool", () => {
  test.use({ storageState: ADMIN_STORAGE_STATE })

  test("every selected item becomes a block of its own", async ({ page }) => {
    const received = await playTool(page, { launchedPage: pickerPage })
    const returnPosts: string[] = []
    page.on("request", (request) => {
      if (request.url() === `${PLATFORM_URL}/deep-link/return`) {
        returnPosts.push(request.method())
      }
    })

    await page.goto(`http://project-331.local/manage/courses/${TOOLS_COURSE_ID}/pages`)
    await openCoursePageInEditor(page, "Tools")
    const blocks = page.getByLabel("Block: External tool")
    await expect(blocks).toHaveCount(2)
    const block = blocks.first()
    await block.getByRole("button", { name: "Choose another tool" }).click()
    await Select.labelled(page, "Tool", block).chooseOption("Browser test tool")
    await block.getByRole("button", { name: "Select content" }).click()

    const dialog = page.getByRole("dialog", { name: "Select content from Browser test tool" })
    const picker = dialog.frameLocator('iframe[title="Browser test tool"]')
    const useSimulations = picker.getByRole("button", { name: "Use two simulations" })
    await continuePastToolNotice(picker, useSimulations)
    await useSimulations.click()

    await expect(dialog).toBeHidden()
    await expect(blocks).toHaveCount(3)
    await expect(blocks.nth(0).getByRole("textbox", { name: "Title" })).toHaveValue("Pendulum")
    await expect(blocks.nth(1).getByRole("textbox", { name: "Title" })).toHaveValue("Orbit")
    // The tool's site posts without our session cookie, so the response is posted once more.
    expect(returnPosts).toStrictEqual(["POST", "POST"])
    expect(received.login?.get("target_link_uri")).toBe("http://lti-tool.test/pick")

    // The existing block can get other content, but only one item.
    await blocks.nth(1).getByRole("button", { name: "Select content" }).click()
    await useSimulations.click()
    await expect(picker.getByText("too_many_items")).toBeVisible()
  })
})
