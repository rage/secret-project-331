import { expect, test } from "@playwright/test"
import { decodeJwt } from "jose"

import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { LTI_CLAIM, playTool, TOOLS_COURSE_ID } from "@/utils/lti/browserTool"
import { continuePastToolNotice } from "@/utils/lti/toolNotice"

// Seeded in seed_lti/platform.rs.
const EMBEDDED_LINK_ID = "171a0000-0000-4a5e-9e6e-c0de00c00005"
const PAGE_URL = "http://project-331.local/org/lti/courses/lti-tools/tools"

/** Stores a value in the page around the frame, reads it back and shows it. */
const PAGE_USING_THE_STORAGE = `<output></output><script>
  const send = (message) => parent.postMessage(message, "http://project-331.local")
  addEventListener("message", ({ data }) => {
    if (data.subject === "lti.put_data.response") {
      send({ subject: "lti.get_data", message_id: "2", key: "greeting" })
    } else if (data.subject === "lti.get_data.response") {
      document.querySelector("output").textContent = "Stored: " + data.value
    }
  })
  send({ subject: "lti.put_data", message_id: "1", key: "greeting", value: "hello" })
</script>`

/** Shows which of some browser features the frame may use. */
const PAGE_SHOWING_ITS_PERMISSIONS = `<output></output><script>
  const names = ["fullscreen", "autoplay", "clipboard-write", "microphone", "camera"]
  const allowed = names.filter((name) => document.featurePolicy.allowsFeature(name))
  document.querySelector("output").textContent = "Allowed: " + allowed.join(", ")
</script>
<button onclick="document.documentElement.requestFullscreen()">Fill the screen</button>
<button onclick="if (confirm('Start again?')) document.querySelector('output').textContent = 'Restarted'">Restart</button>`

test.describe("A tool on a course page", () => {
  test.use({ storageState: "src/states/user@example.com.json" })

  test("opens in a frame that can store data in the page", async ({ page }) => {
    const received = await playTool(page, { launchedPage: PAGE_USING_THE_STORAGE })
    await page.goto(PAGE_URL)
    await selectCourseInstanceIfPrompted(page)
    expect(received.login).toBeUndefined()

    await page.getByRole("button", { name: "Open Embedded tool" }).click()
    const frame = page.frameLocator('iframe[title="Embedded tool"]')
    await continuePastToolNotice(frame, frame.getByText("Stored: hello"))

    expect(received.login?.get("lti_storage_target")).toBe("_parent")
    const claims = decodeJwt(received.launch?.get("id_token") ?? "")
    expect(claims[`${LTI_CLAIM}/resource_link`]).toMatchObject({ id: EMBEDDED_LINK_ID })
    expect(claims[`${LTI_CLAIM}/context`]).toMatchObject({ id: TOOLS_COURSE_ID })
    const presentation = claims[`${LTI_CLAIM}/launch_presentation`]
    expect(presentation).toMatchObject({ document_target: "iframe" })
    expect(presentation).not.toHaveProperty("return_url")
  })

  test("can fill the screen and open dialogs in its frame, but not use the camera", async ({
    page,
  }) => {
    await playTool(page, { launchedPage: PAGE_SHOWING_ITS_PERMISSIONS })
    await page.goto(PAGE_URL)
    await selectCourseInstanceIfPrompted(page)
    await page.getByRole("button", { name: "Open Embedded tool" }).click()
    const frame = page.frameLocator('iframe[title="Embedded tool"]')
    const allowed = frame.getByText("Allowed: fullscreen, autoplay, clipboard-write", {
      exact: true,
    })
    await continuePastToolNotice(frame, allowed)

    page.once("dialog", (dialog) => dialog.accept())
    await frame.getByRole("button", { name: "Restart" }).click()
    await expect(frame.getByText("Restarted")).toBeVisible()

    await frame.getByRole("button", { name: "Fill the screen" }).click()
    await expect.poll(() => page.evaluate(() => document.fullscreenElement?.tagName)).toBe("IFRAME")
  })

  test("opens in a new window when the link says so", async ({ page, context }) => {
    await page.goto(PAGE_URL)
    await selectCourseInstanceIfPrompted(page)
    const link = page.getByRole("link", { name: "Open Tool in a window" })
    const url = (await link.getAttribute("href")) ?? ""
    await expect(link).toHaveAttribute("target", "_blank")

    const toolWindow = await context.newPage()
    const received = await playTool(toolWindow)
    await toolWindow.goto(url)
    await continuePastToolNotice(
      toolWindow,
      toolWindow.getByRole("heading", { name: "Launched the tool" }),
    )
    expect(received.login?.has("lti_storage_target")).toBe(false)
    const claims = decodeJwt(received.launch?.get("id_token") ?? "")
    expect(claims[`${LTI_CLAIM}/launch_presentation`]).toMatchObject({
      document_target: "window",
      return_url: "http://project-331.local/org/lti/courses/lti-tools/tools",
    })
  })
})

test("a signed-out visitor sees the tool but cannot open it", async ({ page }) => {
  await page.goto(PAGE_URL)
  await expect(page.getByRole("heading", { name: "Embedded tool" })).toBeVisible()
  await expect(page.getByText("Log in to open this tool.").first()).toBeVisible()
  await expect(
    page.getByTestId("lti-tool-block").first().getByRole("link", { name: "Log in" }),
  ).toHaveAttribute("href", /return_to=.*lti-tools/)
})
