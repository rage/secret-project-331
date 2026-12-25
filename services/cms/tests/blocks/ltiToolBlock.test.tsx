/**
 * @jest-environment jsdom
 */

"use client"

import { jest } from "@jest/globals"
import type React from "react"
import { act } from "react"
import { createRoot } from "react-dom/client"

import type { Page } from "@/generated/api"

let answer: () => unknown

await jest.unstable_mockModule("@wordpress/block-editor", () => ({
  useBlockEditContext: () => ({ name: "moocfi/lti-tool" }),
  useBlockProps: (props: Record<string, unknown> = {}) => props,
}))
await jest.unstable_mockModule("@wordpress/blocks", () => ({ createBlock: () => ({}) }))
await jest.unstable_mockModule("@wordpress/data", () => ({
  useDispatch: () => ({}),
  useSelect: () => ({}),
}))
await jest.unstable_mockModule("@/blocks/BlockPlaceholderWrapper", () => ({
  default: (props: React.PropsWithChildren<{ title: string; explanation: string }>) => (
    <div>
      {props.title} {props.explanation} {props.children}
    </div>
  ),
}))
await jest.unstable_mockModule("@/components/lti/LtiToolLinkPicker", () => ({
  default: ({ linkId }: { linkId: string }) => `picker of ${linkId}`,
}))
await jest.unstable_mockModule("@/generated/api/@tanstack/react-query.generated", () => ({
  getLtiStatusOptions: () => ({ queryKey: ["status"], queryFn: () => answer() }),
}))
await jest.unstable_mockModule("@/components/lti/useLtiTranslation", () => ({
  useLtiTranslation: () => ({ t: (key: string) => key }),
}))
await jest.unstable_mockModule("@/utils/useCmsTranslation", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: {}, ready: true }),
}))

const { QueryClient, QueryClientProvider } = await import("@tanstack/react-query")
const { default: PageContext } = await import("@/contexts/PageContext")
const { default: LtiToolEditor } = await import("@/blocks/LtiTool/LtiToolEditor")

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const setAttributes = jest.fn()

/** What the editor shows for a block that a teacher made earlier. */
const shownText = async () => {
  const container = document.createElement("div")
  const root = createRoot(container)
  const props = {
    attributes: { resourceLinkId: "link-1" },
    clientId: "block-1",
    setAttributes,
  } as unknown as React.ComponentProps<typeof LtiToolEditor>
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  await act(() => {
    root.render(
      <QueryClientProvider client={client}>
        <PageContext.Provider value={{ page: { course_id: "course-1" } as Page }}>
          <LtiToolEditor {...props} />
        </PageContext.Provider>
      </QueryClientProvider>,
    )
  })
  // The query starts once the render above is done.
  await act(async () => {
    await new Promise((resolve) => {
      setTimeout(resolve, 20)
    })
  })
  const text = container.textContent
  await act(() => root.unmount())
  return text
}

describe("A tool block in the editor", () => {
  it("is edited while LTI is on", async () => {
    answer = () => ({ enabled: true })
    expect(await shownText()).toContain("picker of link-1")
  })

  it.each<[string, () => unknown]>([
    ["LTI is off", () => ({ enabled: false })],
    ["the server does not say", () => Promise.reject(new Error("Service unavailable"))],
  ])("names no tool and changes nothing when %s", async (_when, answers) => {
    answer = answers
    const text = await shownText()
    expect(text).toContain("unsupported-block-placeholder")
    expect(text).not.toMatch(/tool-block|picker/)
    expect(setAttributes).not.toHaveBeenCalled()
  })

  it("claims nothing before the answer", async () => {
    answer = () => new Promise(() => {})
    expect((await shownText())?.trim()).toBe("")
  })
})
