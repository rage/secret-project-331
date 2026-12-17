"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, screen } from "@testing-library/react"

import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"
import { DialogProvider } from "@/shared-module/components"

import AttentionRowActions from "../admin/AttentionRowActions"
import { AttentionRowResultsProvider } from "../admin/attentionRowResults"
import { renderWithTranslations } from "../testing/renderWithTranslations"

jest.unmock("react-i18next")

jest.mock("@/generated/api/sdk.generated", () => ({
  getCreditRegistrationSettings: () => Promise.resolve({ account_linking_enabled: false }),
}))

const item = (overrides: Partial<CreditRegistrationAttentionItem>) =>
  ({
    credit_registration_id: "registration-1",
    course_or_target_id: "course-1",
    course_name: "Introduction to Data Analysis",
    user_id: "user-1",
    first_name: "Maija",
    last_name: "Meikäläinen",
    reasons: [],
    standing: "needs_attention",
    hand_actions: { resubmission: { kind: "refused" }, check_now: null },
    has_linked_number_and_enrolment: false,
    ...overrides,
  }) as unknown as CreditRegistrationAttentionItem

const renderActions = (row: CreditRegistrationAttentionItem, isRegistrationPage = false) =>
  renderWithTranslations(
    <QueryClientProvider client={new QueryClient()}>
      <DialogProvider>
        <AttentionRowResultsProvider>
          <AttentionRowActions item={row} isRegistrationPage={isRegistrationPage} />
        </AttentionRowResultsProvider>
      </DialogProvider>
    </QueryClientProvider>,
  )

describe("AttentionRowActions", () => {
  it("offers Dismiss on a registration that needs attention", () => {
    renderActions(item({ reasons: ["stuck_in_state"] }))
    expect(screen.getByRole("button", { name: "Dismiss" })).toBeInTheDocument()
  })

  it.each(["dismissed", "running_late"] as const)("offers no Dismiss on a %s one", (standing) => {
    renderActions(item({ standing }))
    expect(screen.queryByRole("button", { name: "Dismiss" })).not.toBeInTheDocument()
    expect(screen.getByRole("button", { name: /More/ })).toBeInTheDocument()
  })

  it("offers the attention flag action in More only where asked and the row is flagged", () => {
    renderActions(item({ needs_admin_attention: true }), true)
    fireEvent.click(screen.getByRole("button", { name: /More/ }))
    expect(screen.getByRole("menuitem", { name: "Dismiss the attention flag" })).toBeInTheDocument()
  })

  it("leaves the attention flag action out of the queue rows", () => {
    renderActions(item({ needs_admin_attention: true }))
    fireEvent.click(screen.getByRole("button", { name: /More/ }))
    expect(
      screen.queryByRole("menuitem", { name: "Dismiss the attention flag" }),
    ).not.toBeInTheDocument()
  })

  it("offers Cancel on a registration's own page without the queue's retry window limit", () => {
    renderActions(item({ reasons: ["outcome_uncertain"] }), true)
    fireEvent.click(screen.getByRole("button", { name: /More/ }))
    expect(screen.getByText("Cancel this registration")).toBeInTheDocument()
  })

  it("keeps Cancel off a queue row Sisu still retries", () => {
    renderActions(item({ reasons: ["outcome_uncertain"] }))
    fireEvent.click(screen.getByRole("button", { name: /More/ }))
    expect(screen.queryByText("Cancel this registration")).not.toBeInTheDocument()
  })
})
