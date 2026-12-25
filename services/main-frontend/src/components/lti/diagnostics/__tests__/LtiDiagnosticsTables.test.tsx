"use client"

import "@testing-library/jest-dom"
import { fireEvent, render, screen, within } from "@testing-library/react"

import type { LtiLaunchEntry, LtiServiceCallEntry } from "@/generated/api/types.generated"

import LtiLaunchTable from "../LtiLaunchTable"
import LtiServiceCallTable from "../LtiServiceCallTable"

const launch: LtiLaunchEntry = {
  id: "11111111-1111-4111-8111-111111111111",
  created_at: "2026-12-22T10:00:00Z",
  role: "tool",
  registration_id: "registration",
  registration_name: "Diagnostics platform",
  deployment_id: null,
  message_type: null,
  target: null,
  outcome: "rejected",
  error_code: "unknown_deployment",
  error_detail: "deployment seeded-unknown",
  user_id: null,
  claims: null,
}

const call: LtiServiceCallEntry = {
  id: "22222222-2222-4222-8222-222222222222",
  started_at: "2026-12-22T10:00:00Z",
  lti_platform_registration_id: "registration",
  registration_name: "Diagnostics platform",
  lti_score_id: null,
  user_id: null,
  service: "token",
  http_method: "POST",
  url: "https://diagnostics.lti.example.com/token",
  http_status: 503,
  duration_ms: 120,
  succeeded: false,
  error_message: "The platform answered 503.",
}

const platformRows = (name: string) =>
  within(screen.getByRole("grid", { name }))
    .getAllByRole("row")
    .filter((row) => row.textContent?.includes("Diagnostics platform"))

// The system spec locates these by the same roles, names and texts.
describe("LTI diagnostics tables", () => {
  it("shows why a launch was refused", () => {
    render(<LtiLaunchTable launches={[launch]} caption="diagnostics-launches" />)
    const rows = platformRows("diagnostics-launches")
    expect(rows).toHaveLength(1)

    fireEvent.click(within(rows[0]!).getByRole("button", { name: "diagnostics-show-details" }))
    const dialog = screen.getByRole("dialog", { name: "diagnostics-launch-details" })
    expect(dialog).toHaveTextContent("unknown_deployment")
    expect(dialog).toHaveTextContent("deployment seeded-unknown")
    expect(dialog).toHaveTextContent("diagnostics-reference-id")
    expect(dialog).toHaveTextContent("diagnostics-no-claims")
  })

  it("shows a failed service call", () => {
    render(<LtiServiceCallTable calls={[call]} caption="diagnostics-service-calls" />)
    const rows = platformRows("diagnostics-service-calls")
    expect(rows).toHaveLength(1)
    expect(rows[0]).toHaveTextContent("503")
  })
})
