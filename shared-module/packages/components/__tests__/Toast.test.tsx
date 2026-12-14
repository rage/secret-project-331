"use client"

import { act, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { dismissAllToasts, dismissToast, showToast } from "../src/components/toast/toastQueue"
import { ToastRegion } from "../src/components/toast/ToastRegion"
import { TOAST_TEST_ID } from "../src/components/toast/toastTestIds"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const show = (options: Parameters<typeof showToast>[0]): string => {
  let key = ""
  act(() => {
    key = showToast(options)
  })
  return key
}

describe("ToastRegion", () => {
  afterEach(() => {
    act(() => dismissAllToasts())
    jest.useRealTimers()
  })

  test("renders nothing until a toast is shown", () => {
    renderUi(<ToastRegion />)
    expect(screen.queryByRole("region")).not.toBeInTheDocument()
    show({ tone: "success", title: "Saved" })
    expect(screen.getByRole("region", { name: "Notifications" })).toBeInTheDocument()
  })

  test("a success toast is a polite status, not an alert", () => {
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved", description: "Your profile was updated." })
    const status = screen.getByRole("status")
    expect(status).toHaveTextContent("Saved")
    expect(status).toHaveTextContent("Your profile was updated.")
    expect(status).toHaveAttribute("aria-live", "polite")
    expect(screen.queryByRole("alert")).not.toBeInTheDocument()
  })

  test("an info toast is a polite status", () => {
    renderUi(<ToastRegion />)
    show({ title: "Copied" })
    expect(screen.getByRole("status")).toHaveTextContent("Copied")
  })

  test("an error toast is an assertive alert", () => {
    renderUi(<ToastRegion />)
    show({ tone: "error", title: "Error", description: "Could not save." })
    const alert = screen.getByRole("alert")
    expect(alert).toHaveTextContent("Could not save.")
    expect(alert).toHaveAttribute("aria-live", "assertive")
  })

  test("the description is shown and describes the toast", () => {
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved", description: "Your profile was updated." })
    const toast = screen.getByTestId(TOAST_TEST_ID)
    expect(toast).toHaveAccessibleName("Saved")
    expect(toast).toHaveAccessibleDescription("Your profile was updated.")
    expect(screen.getByText("Your profile was updated.")).toBeVisible()
  })

  test("the close control is a named button that works from the keyboard", async () => {
    const user = userEvent.setup()
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved" })
    const close = within(screen.getByTestId(TOAST_TEST_ID)).getByRole("button", { name: "close" })
    close.focus()
    await user.keyboard("{Enter}")
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("Space closes a toast too", async () => {
    const user = userEvent.setup()
    renderUi(<ToastRegion />)
    show({ tone: "error", title: "Error" })
    within(screen.getByTestId(TOAST_TEST_ID)).getByRole("button", { name: "close" }).focus()
    await user.keyboard(" ")
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("a success toast closes on its own after five seconds", () => {
    jest.useFakeTimers()
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved" })
    act(() => {
      jest.advanceTimersByTime(4900)
    })
    expect(screen.getByTestId(TOAST_TEST_ID)).toBeInTheDocument()
    act(() => {
      jest.advanceTimersByTime(200)
    })
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("a timeout shorter than five seconds is raised to five", () => {
    jest.useFakeTimers()
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved", timeoutMs: 1000 })
    act(() => {
      jest.advanceTimersByTime(4000)
    })
    expect(screen.getByTestId(TOAST_TEST_ID)).toBeInTheDocument()
  })

  test("an error toast closes on its own after fifteen seconds and has a close button", () => {
    jest.useFakeTimers()
    renderUi(<ToastRegion />)
    show({ tone: "error", title: "Error" })
    expect(screen.getByRole("button", { name: "close" })).toBeInTheDocument()
    act(() => {
      jest.advanceTimersByTime(14_900)
    })
    expect(screen.getByTestId(TOAST_TEST_ID)).toBeInTheDocument()
    act(() => {
      jest.advanceTimersByTime(200)
    })
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("the timeout stops while the pointer is on the toasts", async () => {
    jest.useFakeTimers()
    const user = userEvent.setup({ advanceTimers: jest.advanceTimersByTime })
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved" })
    await user.hover(screen.getByTestId(TOAST_TEST_ID))
    act(() => {
      jest.advanceTimersByTime(20_000)
    })
    expect(screen.getByTestId(TOAST_TEST_ID)).toBeInTheDocument()
    await user.unhover(screen.getByTestId(TOAST_TEST_ID))
    act(() => {
      jest.advanceTimersByTime(5100)
    })
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("the timeout stops while keyboard focus is on a toast", () => {
    jest.useFakeTimers()
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved" })
    act(() => {
      screen.getByTestId(TOAST_TEST_ID).focus()
    })
    act(() => {
      jest.advanceTimersByTime(20_000)
    })
    expect(screen.getByTestId(TOAST_TEST_ID)).toBeInTheDocument()
  })

  test("a loading toast has no close button and is closed by its key", () => {
    renderUi(<ToastRegion />)
    const key = show({ tone: "loading", title: "Saving" })
    expect(screen.getByRole("status")).toHaveTextContent("Saving")
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
    act(() => dismissToast(key))
    expect(screen.queryByTestId(TOAST_TEST_ID)).not.toBeInTheDocument()
  })

  test("a toast that is not dismissable but times out has no close button", () => {
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved", isDismissable: false })
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
  })

  test("shows at most three toasts and brings the next one in when one closes", () => {
    renderUi(<ToastRegion />)
    show({ tone: "error", title: "First" })
    show({ tone: "error", title: "Second" })
    show({ tone: "error", title: "Third" })
    const newest = show({ tone: "error", title: "Fourth" })
    expect(screen.getAllByTestId(TOAST_TEST_ID)).toHaveLength(3)
    expect(screen.queryByText("First")).not.toBeInTheDocument()
    act(() => dismissToast(newest))
    expect(screen.getByText("First")).toBeInTheDocument()
  })

  test("dismissAllToasts clears the region", () => {
    renderUi(<ToastRegion />)
    show({ tone: "error", title: "First" })
    show({ tone: "success", title: "Second" })
    act(() => dismissAllToasts())
    expect(screen.queryByRole("region")).not.toBeInTheDocument()
  })

  test("has no axe violations", async () => {
    renderUi(<ToastRegion />)
    show({ tone: "success", title: "Saved", description: "Your profile was updated." })
    show({ tone: "error", title: "Error", description: "Could not save." })
    show({ tone: "loading", title: "Saving" })
    expect(await axe(document.body)).toHaveNoViolations()
  })
})
