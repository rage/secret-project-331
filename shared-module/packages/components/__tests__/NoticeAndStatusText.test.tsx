"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { DescriptionList } from "../src/components/DescriptionList"
import { Notice } from "../src/components/Notice"
import { StatusText } from "../src/components/StatusText"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("Notice", () => {
  test.each(["warning", "danger", "info"] as const)("%s shows its title and body", async (tone) => {
    const { container } = renderUi(
      <Notice tone={tone} title="The last check failed">
        <DescriptionList size="compact" items={[{ label: "Error", value: "Timeout" }]} />
      </Notice>,
    )
    expect(screen.getByText("The last check failed")).toBeInTheDocument()
    expect(screen.getByRole("definition")).toHaveTextContent("Timeout")
    expect(container.querySelector("svg")).not.toBeNull()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("icon null drops the glyph", () => {
    const { container } = renderUi(<Notice tone="info" title="Fact" icon={null} />)
    expect(container.querySelector("svg")).toBeNull()
  })
})

describe("StatusText", () => {
  test("neutral is text only", async () => {
    const { container } = renderUi(<StatusText>Not in Sisu</StatusText>)
    expect(screen.getByText("Not in Sisu")).toBeInTheDocument()
    expect(container.querySelector("svg")).toBeNull()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("problem adds a decorative warning glyph", async () => {
    const { container } = renderUi(<StatusText tone="problem">Could not check</StatusText>)
    expect(container.querySelector('[aria-hidden="true"] svg')).not.toBeNull()
    expect(container).toHaveTextContent("Could not check")
    expect(await axe(container)).toHaveNoViolations()
  })
})
