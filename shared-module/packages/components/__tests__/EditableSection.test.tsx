"use client"

import { act, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"
import React from "react"

import { EditableSection } from "../src/components/EditableSection"
import { dismissAllToasts } from "../src/components/toast/toastQueue"
import { ToastRegion } from "../src/components/toast/ToastRegion"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

interface HarnessProps {
  onSave?: () => Promise<boolean>
  onCancel?: () => void
}

const Harness: React.FC<HarnessProps> = ({ onSave = () => Promise.resolve(true), onCancel }) => (
  <>
    <EditableSection
      title="Name and contact"
      onSave={onSave}
      {...(onCancel ? { onCancel } : {})}
      form={
        <label>
          First name <input name="first_name" defaultValue="Ada" />
        </label>
      }
    >
      <p>Ada Lovelace</p>
    </EditableSection>
    <ToastRegion />
  </>
)

const editButton = () => screen.getByRole("button", { name: "Edit Name and contact" })

describe("EditableSection", () => {
  afterEach(() => {
    act(() => dismissAllToasts())
  })

  test("shows the saved values and an Edit button named after the section", () => {
    renderUi(<Harness />)
    expect(screen.getByRole("region", { name: "Name and contact" })).toBeInTheDocument()
    expect(screen.getByText("Ada Lovelace")).toBeVisible()
    expect(editButton()).toHaveTextContent("Edit")
    expect(screen.queryByRole("form")).not.toBeInTheDocument()
  })

  test("Edit opens the form and focuses its first field", async () => {
    const user = userEvent.setup()
    renderUi(<Harness />)
    await user.click(editButton())
    const form = screen.getByRole("form", { name: "Name and contact" })
    expect(within(form).getByRole("textbox", { name: "First name" })).toHaveFocus()
    expect(screen.queryByText("Ada Lovelace")).not.toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /Edit/ })).not.toBeInTheDocument()
  })

  test("works from the keyboard: Enter on Edit, Enter in a field saves", async () => {
    const user = userEvent.setup()
    const onSave = jest.fn(() => Promise.resolve(true))
    renderUi(<Harness onSave={onSave} />)
    await user.tab()
    expect(editButton()).toHaveFocus()
    await user.keyboard("{Enter}")
    await user.keyboard("x{Enter}")
    expect(onSave).toHaveBeenCalledTimes(1)
    expect(await screen.findByText("Ada Lovelace")).toBeVisible()
  })

  test("a save shows the Saved toast as a status and returns focus to Edit", async () => {
    const user = userEvent.setup()
    renderUi(<Harness />)
    await user.click(editButton())
    await user.click(screen.getByRole("button", { name: "Save" }))
    expect(await screen.findByRole("status")).toHaveTextContent("Saved")
    expect(editButton()).toHaveFocus()
  })

  test("Cancel calls onCancel, shows no toast and returns focus to Edit", async () => {
    const user = userEvent.setup()
    const onCancel = jest.fn()
    const onSave = jest.fn(() => Promise.resolve(true))
    renderUi(<Harness onSave={onSave} onCancel={onCancel} />)
    await user.click(editButton())
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect(onSave).not.toHaveBeenCalled()
    expect(screen.queryByRole("status")).not.toBeInTheDocument()
    expect(editButton()).toHaveFocus()
  })

  test("a rejected save is shown inside the form and editing continues", async () => {
    const user = userEvent.setup()
    renderUi(<Harness onSave={() => Promise.reject(new Error("The server is down"))} />)
    await user.click(editButton())
    await user.click(screen.getByRole("button", { name: "Save" }))
    const form = screen.getByRole("form", { name: "Name and contact" })
    expect(await within(form).findByRole("alert")).toHaveTextContent("The server is down")
    expect(screen.queryByRole("status")).not.toBeInTheDocument()
  })

  test("a save that resolves false keeps the form open without a toast or an error", async () => {
    const user = userEvent.setup()
    renderUi(<Harness onSave={() => Promise.resolve(false)} />)
    await user.click(editButton())
    await user.click(screen.getByRole("button", { name: "Save" }))
    expect(screen.getByRole("form", { name: "Name and contact" })).toBeInTheDocument()
    expect(screen.queryByRole("status")).not.toBeInTheDocument()
    expect(screen.queryByRole("alert")).not.toBeInTheDocument()
  })

  test("the form is capped at the form width token", async () => {
    const user = userEvent.setup()
    renderUi(<Harness />)
    await user.click(editButton())
    expect(screen.getByRole("form")).toHaveStyle({ maxWidth: "var(--layout-form-max-width)" })
  })

  test("has no axe violations in either mode", async () => {
    const user = userEvent.setup()
    const { container } = renderUi(<Harness />)
    expect(await axe(container)).toHaveNoViolations()
    await user.click(editButton())
    expect(await axe(container)).toHaveNoViolations()
  })
})
