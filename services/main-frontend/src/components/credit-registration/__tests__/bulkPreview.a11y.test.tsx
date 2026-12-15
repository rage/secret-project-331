"use client"

import "@testing-library/jest-dom"
import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type {
  AdminBulkTransitionResult,
  AdminCreditRegistrationRow,
} from "@/generated/api/types.generated"

import { BulkOutcome } from "../admin/AdminBulkTransitionDialog"
import { READY_TO_SUBMIT } from "../admin/TransitionTargetSelect"
import { useBulkRun } from "../admin/useBulkRun"

expect.extend(toHaveNoViolations)

jest.mock("react-i18next", () => {
  const en: Record<string, string> = {
    ...jest.requireActual("@/shared-module/common/locales/en/main-frontend.json"),
    ...jest.requireActual("@/shared-module/common/locales/en/credit-registration.json"),
  }
  const t = (key: string, options: Record<string, string | number> = {}) => {
    const count = options.count
    const pluralKey =
      typeof count === "number" ? `${key}_${new Intl.PluralRules("en").select(count)}` : null
    const template = (pluralKey && en[pluralKey]) ?? en[key] ?? key
    return template.replaceAll(/\{\{(\w+)\}\}/g, (_match, name: string) => String(options[name]))
  }
  return {
    useTranslation: () => ({
      t,
      i18n: { language: "en", changeLanguage: () => Promise.resolve() },
    }),
  }
})

const row = (id: string, firstName: string): AdminCreditRegistrationRow =>
  ({
    id,
    first_name: firstName,
    last_name: "Student",
    course_name: "Introduction to Programming",
  }) as AdminCreditRegistrationRow

const rowsById = new Map([
  ["a", row("a", "Aino")],
  ["b", row("b", "Bertil")],
  ["c", row("c", "Cecilia")],
])

describe("the bulk preview", () => {
  test("counts what will change and what is skipped, and each group opens to its students", async () => {
    const { container } = render(
      <BulkOutcome
        isPreview
        choice={READY_TO_SUBMIT}
        rowsById={rowsById}
        totals={{
          appliedIds: ["a", "b"],
          skipped: [{ refusal: "submission_uncertain", count: 1, credit_registration_ids: ["c"] }],
          notFoundCount: 0,
        }}
      />,
    )
    expect(screen.getByRole("button", { name: "Send again: 2 registrations" })).toBeInTheDocument()
    const skipped = screen.getByRole("button", { name: /^1 skipped: We do not know whether Sisu/ })
    expect(screen.queryByText("Cecilia Student")).not.toBeInTheDocument()

    fireEvent.click(skipped)
    expect(await screen.findByRole("link", { name: "Cecilia Student" })).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("says when selected rows no longer exist", () => {
    render(
      <BulkOutcome
        isPreview
        choice={READY_TO_SUBMIT}
        rowsById={rowsById}
        totals={{ appliedIds: ["a"], skipped: [], notFoundCount: 2 }}
      />,
    )
    expect(screen.getByText("2 selected registrations no longer exist.")).toBeInTheDocument()
  })
})

const okResult = (batch: string[]): AdminBulkTransitionResult => ({
  applied_count: batch.length,
  applied_credit_registration_ids: batch,
  skipped: [],
  not_found_count: 0,
  max_rows_per_call: 500,
  is_dry_run: false,
})

describe("a bulk run", () => {
  const ids = Array.from({ length: 1200 }, (_, index) => `id-${index}`)

  test("warns before leaving only while it runs", async () => {
    const pending: (() => void)[] = []
    const send = jest.fn(
      (batch: string[]) =>
        new Promise<AdminBulkTransitionResult>((resolve) => {
          pending.push(() => resolve(okResult(batch)))
        }),
    )
    const { result } = renderHook(() => useBulkRun(send))
    act(() => {
      void result.current.start(ids.slice(0, 10))
    })
    const leaving = new Event("beforeunload", { cancelable: true })
    window.dispatchEvent(leaving)
    expect(leaving.defaultPrevented).toBe(true)

    await act(() => {
      pending.forEach((resolve) => resolve())
      return Promise.resolve()
    })
    await waitFor(() => expect(result.current.state.kind).toBe("finished"))
    const leavingAfter = new Event("beforeunload", { cancelable: true })
    window.dispatchEvent(leavingAfter)
    expect(leavingAfter.defaultPrevented).toBe(false)
  })

  test("stops on a failed batch and continues with only the rest", async () => {
    const send = jest
      .fn<Promise<AdminBulkTransitionResult>, [string[]]>()
      .mockImplementationOnce((batch) => Promise.resolve(okResult(batch)))
      .mockRejectedValueOnce(new Error("Gateway timeout"))
      .mockImplementation((batch) => Promise.resolve(okResult(batch)))
    const { result } = renderHook(() => useBulkRun(send))

    await act(async () => {
      await result.current.start(ids)
    })
    expect(result.current.state).toMatchObject({
      kind: "stopped",
      sentCount: 500,
      totalCount: 1200,
    })

    await act(async () => {
      await result.current.continueRun()
    })
    expect(result.current.state).toMatchObject({ kind: "finished", totalCount: 1200 })
    const sent = send.mock.calls.flatMap(([batch]) => batch)
    // The failed batch is sent again; nothing that went through is.
    expect(sent.filter((id) => id === "id-0")).toHaveLength(1)
    expect(sent.filter((id) => id === "id-500")).toHaveLength(2)
    if (result.current.state.kind === "finished") {
      expect(result.current.state.totals.appliedIds).toHaveLength(1200)
    }
  })
})
