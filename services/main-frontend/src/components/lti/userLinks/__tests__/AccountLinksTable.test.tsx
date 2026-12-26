"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type { LtiUserLinkWithPlatform } from "@/generated/api/types.generated"

import AccountLinksTable from "../AccountLinksTable"

const mockRemove = jest.fn((_options: unknown) => Promise.resolve(null))
jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  removeLtiLinkOfUserMutation: () => ({ mutationFn: (options: unknown) => mockRemove(options) }),
}))
jest.mock("@/shared-module/common/hooks/useUserInfo", () => ({
  __esModule: true,
  default: () => ({ data: { user_id: "admin" } }),
}))

const openRemoveDialog = (changes: Partial<LtiUserLinkWithPlatform>) => {
  const link: LtiUserLinkWithPlatform = {
    id: "link-1",
    created_at: "2026-01-01T00:00:00Z",
    last_used_at: "2026-01-02T00:00:00Z",
    lti_platform_registration_id: "platform-1",
    platform_name: "Moodle",
    sub: "learner-7",
    user_id: "account",
    is_account_deleted: false,
    account_email: "maija@example.com",
    account_first_name: "Maija",
    account_last_name: "Mallikas",
    ...changes,
  }
  render(
    <QueryClientProvider client={new QueryClient()}>
      <AccountLinksTable links={[link]} showAccount onRemoved={() => Promise.resolve()} />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole("button", { name: "user-links-admin-remove" }))
  return screen.getByRole("dialog")
}

/** The dialog hides the table from the accessibility tree. */
const accountLink = () => screen.queryByRole("link", { name: "Maija Mallikas", hidden: true })

describe("LTI account links", () => {
  it("are removed after saying what can happen then", async () => {
    const dialog = openRemoveDialog({})
    expect(accountLink()).toBeInTheDocument()
    expect(dialog).toHaveTextContent("Maija Mallikas, maija@example.com")
    expect(dialog).toHaveTextContent("learner-7")
    expect(dialog).toHaveTextContent("user-links-admin-remove-can-relink")
    expect(dialog).toHaveTextContent("user-links-admin-old-account-scores")
    fireEvent.click(within(dialog).getByRole("button", { name: "user-links-admin-remove" }))
    await waitFor(() =>
      expect(mockRemove).toHaveBeenCalledWith({ path: { user_id: "account", link_id: "link-1" } }),
    )
  })

  it("show a deleted account without a link to its page", () => {
    const dialog = openRemoveDialog({
      is_account_deleted: true,
      account_email: null,
      account_first_name: null,
      account_last_name: null,
    })
    expect(within(dialog).getByText("account")).toBeInTheDocument()
    expect(screen.getByText("user-links-admin-account-deleted")).toBeInTheDocument()
    expect(accountLink()).toBeNull()
  })

  it("warn an admin that their own link is removed as their own", () => {
    const dialog = openRemoveDialog({ user_id: "admin" })
    expect(dialog).toHaveTextContent("user-links-admin-remove-own-link")
    expect(dialog).not.toHaveTextContent("user-links-admin-remove-can-relink")
  })
})
