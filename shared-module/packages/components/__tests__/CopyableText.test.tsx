"use client"

import { render, screen } from "@testing-library/react"

import { CopyableText } from "../src/components/CopyableText"

describe("CopyableText", () => {
  test("shows the value and names the button that copies it", () => {
    render(<CopyableText value="https://example.com/login" copyLabel="Copy login URL" />)
    expect(screen.getByText("https://example.com/login")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Copy login URL" })).toBeInTheDocument()
  })
})
