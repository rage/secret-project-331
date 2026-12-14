"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { EmptyValue } from "../src/components/EmptyValue"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("EmptyValue", () => {
  test("shows an em dash that assistive tech does not read", () => {
    renderUi(<EmptyValue />)
    expect(screen.getByText("—")).toHaveAttribute("aria-hidden", "true")
  })

  test("is read as None by default", () => {
    renderUi(<EmptyValue />)
    expect(screen.getByText("None")).toBeInTheDocument()
  })

  test("is read as the label it is given", () => {
    renderUi(<EmptyValue label="No grade" />)
    expect(screen.getByText("No grade")).toBeInTheDocument()
    expect(screen.queryByText("None")).not.toBeInTheDocument()
  })

  test("has no axe violations in a table cell", async () => {
    const { container } = renderUi(
      <table>
        <tbody>
          <tr>
            <th scope="row">Grade</th>
            <td>
              <EmptyValue />
            </td>
          </tr>
        </tbody>
      </table>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
