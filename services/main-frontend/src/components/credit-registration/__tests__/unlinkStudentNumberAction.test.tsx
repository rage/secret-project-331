"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, screen } from "@testing-library/react"

import { DialogProvider } from "@/shared-module/components"

import UnlinkStudentNumberAction, { UNLINK_PRESENTATION } from "../admin/UnlinkStudentNumberAction"
import { renderWithTranslations } from "../testing/renderWithTranslations"

jest.unmock("react-i18next")

jest.mock("@/generated/api/sdk.generated", () => ({
  adminUnlinkStudentNumber: jest.fn(),
}))

const renderAction = (
  presentation: (typeof UNLINK_PRESENTATION)[keyof typeof UNLINK_PRESENTATION],
) =>
  renderWithTranslations(
    <QueryClientProvider client={new QueryClient()}>
      <DialogProvider>
        <UnlinkStudentNumberAction
          verifiedStudentNumberId="link-1"
          number="012345678"
          presentation={presentation}
        />
      </DialogProvider>
    </QueryClientProvider>,
  )

describe("UnlinkStudentNumberAction", () => {
  it("opens the reason dialog from its own button", () => {
    renderAction(UNLINK_PRESENTATION.button)
    fireEvent.click(screen.getByRole("button", { name: "Unlink" }))
    expect(screen.getByRole("dialog")).toHaveTextContent("012345678")
  })

  it("keeps the action in a menu for a table row", () => {
    renderAction(UNLINK_PRESENTATION.menu)
    expect(screen.queryByRole("button", { name: "Unlink" })).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: /012345678/ }))
    expect(screen.getByRole("menuitem", { name: "Unlink" })).toBeInTheDocument()
  })
})
