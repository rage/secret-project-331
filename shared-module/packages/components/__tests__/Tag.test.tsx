"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Tag } from "../src/components/Tag"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("Tag", () => {
  test("is plain text with no role or state", () => {
    renderUi(<Tag data-testid="tag">Old version of the platform</Tag>)
    const tag = screen.getByTestId("tag")
    expect(tag).toHaveTextContent("Old version of the platform")
    expect(tag).not.toHaveAttribute("role")
  })

  test("hides its icon from assistive tech", () => {
    renderUi(
      <Tag data-testid="tag" icon={<svg data-testid="icon" />}>
        Archived
      </Tag>,
    )
    // oxlint-disable-next-line testing-library/no-node-access
    expect(screen.getByTestId("icon").parentElement).toHaveAttribute("aria-hidden", "true")
    expect(screen.getByTestId("tag")).toHaveTextContent("Archived")
  })

  test("draws its text in a token that is AA on the card surface", () => {
    renderUi(<Tag data-testid="tag">Archived</Tag>)
    expect(screen.getByTestId("tag")).toHaveStyle({
      color: "var(--color-gray-600)",
      background: "var(--surface-card)",
    })
  })

  test("has no axe violations", async () => {
    const { container } = renderUi(
      <p>
        Databases <Tag>Old version of the platform</Tag>
      </p>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
