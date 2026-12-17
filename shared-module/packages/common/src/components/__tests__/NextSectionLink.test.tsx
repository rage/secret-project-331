"use client"

import type { UseMutationResult } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import React from "react"

import NextSectionLink from "../../../../../../services/main-frontend/src/components/course-material/ContentRenderer/moocfi/NavigationContainer/NextSectionLink"

jest.mock("next/link", () => ({
  __esModule: true,
  default: ({ children, href, ...rest }: React.ComponentProps<"a">) => (
    <a href={href} {...rest}>
      {children}
    </a>
  ),
}))
jest.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, options?: { title?: string }) =>
      options?.title ? `${key}:${options.title}` : key,
  }),
}))
jest.mock("../../img/arrow.svg", () => () => null)
jest.mock("../../img/backarrow.svg", () => () => null)
jest.mock("../../img/up-arrow.svg", () => () => null)

const base = {
  title: "Next",
  subtitle: "Sub",
  nextTitle: "Runestones",
  url: "/next",
  currentPageRead: false,
  pageReadStatusMutation: {
    mutate: jest.fn(),
    isPending: false,
  } as unknown as UseMutationResult<void, unknown, boolean, unknown>,
}

describe("NextSectionLink", () => {
  test("names the previous page when a title is given", () => {
    render(<NextSectionLink {...base} previous="/prev" previousTitle="Chapter front page" />)
    expect(
      screen.getByRole("link", { name: "previous-page-named:Chapter front page" }),
    ).toHaveAttribute("href", "/prev")
  })

  test("falls back to the generic label", () => {
    render(<NextSectionLink {...base} previous="/prev" />)
    expect(screen.getByRole("link", { name: "previous-page" })).toBeInTheDocument()
  })
})
