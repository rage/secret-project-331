import { once } from "node:events"
import { readFile } from "node:fs/promises"
import { createServer } from "node:http"
import { type AddressInfo, connect } from "node:net"
import path from "node:path"

import type { Page, Route } from "@playwright/test"
import { importPKCS8, SignJWT } from "jose"

import { ORIGIN } from "../creditRegistration"

export const PLATFORM_URL = `${ORIGIN}/api/v0/lti/platform`
export const LTI_CLAIM = "https://purl.imsglobal.org/spec/lti/claim"
// Seeded in seed_lti/platform.rs.
export const TOOL_LAUNCH_URL = "http://lti-tool.test/launch"
export const TOOLS_COURSE_ID = "171a0000-0000-4a5e-9e6e-c0de00c00003"

const PRIVATE_KEY_PATH = path.join(
  __dirname,
  "../../../../services/headless-lms/server/src/controllers/mock_lti_platform/test_private_key.pem",
)

/** Signs a message as the seeded tool. */
export async function signAsTool(claims: Record<string, unknown>): Promise<string> {
  const key = await importPKCS8(await readFile(PRIVATE_KEY_PATH, "utf8"), "RS256")
  return await new SignJWT(claims)
    .setProtectedHeader({ alg: "RS256" })
    .setIssuedAt()
    .setExpirationTime("5m")
    .sign(key)
}

interface PlayedTool {
  redirectUri?: string
  /** What the tool shows once it is launched. */
  launchedPage?: string | ((idToken: string) => string | Promise<string>)
}

/** This machine's address towards the app, so that a server on it is in the app's network. */
async function addressFacingApp(): Promise<string> {
  const socket = connect(80, new URL(PLATFORM_URL).hostname)
  await once(socket, "connect")
  const { address } = socket.address() as AddressInfo
  socket.destroy()
  return address
}

/**
 * Answers routes with pages from a real server. Chrome takes a page from `route.fulfill` as one from
 * the public internet, and does not let it send a frame on to the app in a private network.
 */
async function servePages(page: Page) {
  const pages: string[] = []
  const server = createServer((request, response) => {
    response.setHeader("Content-Type", "text/html")
    response.end(pages[Number(request.url?.slice(1))])
  })
  server.listen(0, await addressFacingApp())
  await once(server, "listening")
  page.once("close", () => server.close())
  const { address, port } = server.address() as AddressInfo
  return async (route: Route, html: string) => {
    const index = pages.push(html) - 1
    await route.continue({ url: `http://${address}:${port}/${index}` })
  }
}

/**
 * Plays the external tool on another site: answers the login initiation with a redirect to our auth
 * endpoint, and the launch with a page. Returns what the tool received at its two URLs.
 */
export async function playTool(
  page: Page,
  { redirectUri = TOOL_LAUNCH_URL, launchedPage = "<h1>Launched the tool</h1>" }: PlayedTool = {},
) {
  const received: { login?: URLSearchParams; launch?: URLSearchParams } = {}
  const answer = await servePages(page)
  await page.route(/^https?:\/\/lti-tool\.test\//, async (route) => {
    const request = route.request()
    const form = new URLSearchParams(request.postData() ?? "")
    if (new URL(request.url()).pathname === "/login") {
      received.login = form
      const query = new URLSearchParams({
        client_id: form.get("client_id") ?? "",
        login_hint: form.get("login_hint") ?? "",
        lti_message_hint: form.get("lti_message_hint") ?? "",
        redirect_uri: redirectUri,
        response_type: "id_token",
        response_mode: "form_post",
        scope: "openid",
        prompt: "none",
        nonce: "system-test-nonce",
        state: "system-test-state",
      })
      const authUrl = JSON.stringify(`${PLATFORM_URL}/auth?${query.toString()}`)
      await answer(route, `<script>location.assign(${authUrl})</script>`)
      return
    }
    received.launch = form
    const html =
      typeof launchedPage === "string"
        ? launchedPage
        : await launchedPage(form.get("id_token") ?? "")
    await answer(route, html)
  })
  return received
}
