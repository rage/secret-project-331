"use client"

import { screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { DescriptionList } from "../src/components/DescriptionList"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("DescriptionList", () => {
  test("pairs each term with its detail", async () => {
    const { container } = renderUi(
      <DescriptionList items={[{ label: "Grade", value: "4", secondary: "Set by the teacher" }]} />,
    )
    const term = screen.getByRole("term")
    expect(term).toHaveTextContent("Grade")
    expect(screen.getByRole("definition")).toHaveTextContent("4Set by the teacher")
    expect(await axe(container)).toHaveNoViolations()
  })

  test("renders sections as headings over their own lists", async () => {
    const { container } = renderUi(
      <DescriptionList
        sectionHeadingLevel={4}
        sections={[
          { label: "Student", items: [{ label: "Enrollment kind", value: "Open university" }] },
          { label: "Course", items: [{ label: "Course code", value: "AYTKT21018" }] },
        ]}
      />,
    )
    const headings = screen.getAllByRole("heading", { level: 4 })
    expect(headings.map((h) => h.textContent)).toEqual(["Student", "Course"])
    expect(container.querySelectorAll("dl")).toHaveLength(2)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("puts an aside in the same detail as its value", async () => {
    const { container } = renderUi(
      <DescriptionList
        size="compact"
        items={[
          {
            label: "Sisu person",
            value: "hy-hlo-48210377",
            aside: <a href="https://sisu.example.com/attainments">Attainments</a>,
          },
        ]}
      />,
    )
    const detail = screen.getByRole("definition")
    expect(detail).toHaveTextContent("hy-hlo-48210377")
    expect(within(detail).getByRole("link", { name: "Attainments" })).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("row layout keeps the term and detail semantics", async () => {
    const { container } = renderUi(
      <DescriptionList
        layout="row"
        items={[
          { label: "Affects", value: "All students" },
          { label: "Since", value: "2026-12-03" },
        ]}
      />,
    )
    expect(screen.getAllByRole("term")).toHaveLength(2)
    expect(screen.getAllByRole("definition")).toHaveLength(2)
    expect(await axe(container)).toHaveNoViolations()
  })
})
