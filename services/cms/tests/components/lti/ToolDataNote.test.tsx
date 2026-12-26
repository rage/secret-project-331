/**
 * @jest-environment jsdom
 */

"use client"

import { jest } from "@jest/globals"
import { render } from "@testing-library/react"

await jest.unstable_mockModule("@/components/lti/useLtiTranslation", () => ({
  useLtiTranslation: () => ({ t: (key: string) => key }),
}))

const { default: ToolDataNote } = await import("@/components/lti/ToolDataNote")

describe("The note of what a tool receives", () => {
  it.each([
    [true, true, "tool-block-data-name-and-email"],
    [true, false, "tool-block-data-name"],
    [false, true, "tool-block-data-email"],
    [false, false, "tool-block-data-not-personal"],
  ])("follows its settings (name %s, email %s)", (shares_name, shares_email, key) => {
    const { container } = render(
      <ToolDataNote
        tool={{
          lti_tool_registration_id: "tool-1",
          name: "Simulator",
          content_picker_url: null,
          tool_origins: [],
          allow_media_capture: false,
          shares_name,
          shares_email,
        }}
      />,
    )
    expect(container.textContent).toBe(`tool-block-data-launch ${key}`)
  })
})
