/**
 * @jest-environment jsdom
 */

"use client"

import { jest } from "@jest/globals"
import { act } from "react"
import { createRoot } from "react-dom/client"

import type { LtiAvailableTool, LtiToolLink } from "@/generated/api/types.generated"

const LINK: LtiToolLink = {
  id: "link-1",
  course_id: "course-1",
  is_available: true,
  lti_tool_registration_id: "tool-1",
  placement: "block",
  settings: { title: "Simulation", custom_parameters: {}, opens_in_new_window: false },
  tool_name: "Simulator",
}

const TOOL: LtiAvailableTool = {
  lti_tool_registration_id: "tool-1",
  name: "Simulator",
  content_picker_url: "http://example.com/pick",
  tool_origins: ["http://tool.example.com"],
  allow_media_capture: false,
  shares_name: true,
  shares_email: true,
}

let loadLink: () => LtiToolLink
let tools: LtiAvailableTool[]

await jest.unstable_mockModule("@/generated/api/@tanstack/react-query.generated", () => ({
  createCmsLtiToolLinkMutation: () => ({ mutationFn: jest.fn() }),
  updateCmsLtiToolLinkMutation: () => ({ mutationFn: jest.fn() }),
  getCmsLtiAvailableToolsOptions: () => ({ queryKey: ["tools"], queryFn: () => tools }),
  getCmsLtiToolLinkOptions: () => ({ queryKey: ["link"], queryFn: () => loadLink() }),
}))
await jest.unstable_mockModule("@/components/lti/useLtiTranslation", () => ({
  useLtiTranslation: () => ({ t: (key: string) => key }),
}))

const { QueryClient, QueryClientProvider } = await import("@tanstack/react-query")
const { default: LtiToolLinkPicker } = await import("@/components/lti/LtiToolLinkPicker")

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const onLinkIdChange = jest.fn()
let unmount: () => void

const mount = async (placement: LtiToolLink["placement"]) => {
  const container = document.createElement("div")
  document.body.append(container)
  const root = createRoot(container)
  unmount = () => {
    root.unmount()
    container.remove()
  }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  await act(() => {
    root.render(
      <QueryClientProvider client={client}>
        <LtiToolLinkPicker
          courseId="course-1"
          placement={placement}
          linkId="link-1"
          onLinkIdChange={onLinkIdChange}
        />
      </QueryClientProvider>,
    )
  })
  // The link loads once the render above is done, and only then the tools.
  for (let round = 0; round < 2; round++) {
    await act(async () => {
      await new Promise((resolve) => {
        setTimeout(resolve, 0)
      })
    })
  }
  return container
}

const buttons = (container: HTMLElement) =>
  [...container.querySelectorAll("button")].filter((button) =>
    button.textContent?.includes("tool-block-change"),
  )

beforeEach(() => {
  tools = [TOOL]
  onLinkIdChange.mockClear()
})

afterEach(async () => {
  await act(() => unmount())
})

describe("The link of a placed tool", () => {
  it("can be edited in its own course", async () => {
    loadLink = () => LINK
    const container = await mount("block")
    expect(container.querySelector("form")).not.toBeNull()
    expect(container.textContent).not.toContain("tool-block-other-course")
    expect(buttons(container)).toHaveLength(1)
  })

  it.each([
    ["a tool that has a picker", [TOOL], true],
    ["a tool without a picker", [{ ...TOOL, content_picker_url: null }], false],
    ["no available tool", [], false],
  ])("with %s, offers other content only from a picker", async (_, available, isOffered) => {
    loadLink = () => LINK
    tools = available
    const text = (await mount("block")).textContent ?? ""
    expect(text.includes("tool-block-replace-content-help")).toBe(isOffered)
    expect(text.includes("tool-block-select-one")).toBe(isOffered)
  })

  it.each(["block", "exercise"] as const)(
    "of another course can only be replaced (%s)",
    async (placement) => {
      loadLink = () => ({ ...LINK, placement, course_id: "course-2" })
      const container = await mount(placement)
      expect(container.textContent).toContain("tool-block-other-course")
      expect(container.querySelector("form")).toBeNull()
      expect(buttons(container)).toHaveLength(1)
      await act(() => buttons(container)[0]?.click())
      expect(onLinkIdChange).toHaveBeenCalledWith(null)
    },
  )

  it("that cannot be read can be replaced", async () => {
    loadLink = () => {
      throw new Error("Forbidden")
    }
    const container = await mount("block")
    expect(container.querySelector("form")).toBeNull()
    expect(buttons(container)).toHaveLength(1)
  })
})
