"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { FormSection } from "../src/components/FormSection"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("FormSection", () => {
  test("is a group named by its heading, with the description under it", () => {
    renderUi(
      <FormSection title="Find another account" description="By student number or name">
        <p>Fields</p>
      </FormSection>,
    )
    const section = screen.getByRole("group", { name: "Find another account" })
    expect(screen.getByRole("heading", { level: 3, name: "Find another account" })).toBeVisible()
    expect(section).toHaveTextContent("By student number or name")
  })

  test("puts the aside in the title row, after the heading", async () => {
    const { container } = renderUi(
      <FormSection
        title="People on the enrollment list"
        aside={<a href="https://example.com/enrollments">Enrollments</a>}
        headingLevel={2}
      >
        <p>Table</p>
      </FormSection>,
    )
    const heading = screen.getByRole("heading", { level: 2, name: "People on the enrollment list" })
    const link = screen.getByRole("link", { name: "Enrollments" })
    expect(heading.parentElement).toBe(link.parentElement)
    expect(heading.nextElementSibling).toBe(link)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("is no landmark, so a table named like it does not repeat a region", async () => {
    const { container } = renderUi(
      <FormSection title="People on the enrollment list">
        <div role="region" aria-label="People on the enrollment list">
          <p>Table</p>
        </div>
      </FormSection>,
    )
    expect(screen.getAllByRole("region")).toHaveLength(1)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("leaves the aside out without a title", () => {
    renderUi(
      <FormSection aside={<a href="https://example.com">Enrollments</a>}>
        <p>Table</p>
      </FormSection>,
    )
    expect(screen.queryByRole("link")).not.toBeInTheDocument()
  })

  test("draws its rule with its own token and drops the padding after the last section", () => {
    renderUi(
      <div>
        <FormSection title="First">
          <p>One</p>
        </FormSection>
        <FormSection title="Last">
          <p>Two</p>
        </FormSection>
      </div>,
    )
    const first = screen.getByRole("group", { name: "First" })
    const last = screen.getByRole("group", { name: "Last" })
    expect(getComputedStyle(first).borderTop).toBe("1px solid var(--form-section-rule)")
    expect(getComputedStyle(first).paddingBottom).not.toBe("0px")
    expect(getComputedStyle(last).paddingBottom).toBe("0px")
  })
})
