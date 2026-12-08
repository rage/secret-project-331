import { fireEvent, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import { PasteError, type PasteLink } from "@/util/paste"

import PasteHelp, { type PasteHelpProps } from "./PasteHelp"

const LINK: PasteLink = { url: "https://courses.example/shared-submissions/abc", pasteId: "abc" }

const open = () => fireEvent.click(screen.getByRole("button", { name: "need-help" }))
const createLink = () => fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))

const renderHelp = ({
  answerSaveStatus = "saved",
  createPaste = vi.fn(() => Promise.resolve(LINK)),
  removePaste = vi.fn(() => Promise.resolve()),
}: {
  answerSaveStatus?: PasteHelpProps["answerSaveStatus"]
  createPaste?: () => Promise<PasteLink>
  removePaste?: (pasteId: string) => Promise<void>
} = {}) =>
  render(
    <PasteHelp
      answerSaveStatus={answerSaveStatus}
      createPaste={createPaste}
      removePaste={removePaste}
    />,
  )

describe("<PasteHelp />", () => {
  it("starts closed and explains the link once opened", () => {
    renderHelp()
    expect(screen.queryByText("paste-description")).toBeNull()
    open()
    expect(screen.getByText("paste-description")).toBeInTheDocument()
  })

  it("asks the host for the link and shows it with copy and remove buttons", async () => {
    const createPaste = vi.fn(() => Promise.resolve(LINK))
    renderHelp({ createPaste })
    open()
    createLink()
    expect(await screen.findByText(LINK.url)).toBeInTheDocument()
    expect(createPaste).toHaveBeenCalledWith()
    expect(screen.getByRole("button", { name: "paste-copy-link" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "paste-remove-link" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "paste-create-link" })).toBeNull()
  })

  it("removes the link and lets the student make a new one", async () => {
    const removePaste = vi.fn(() => Promise.resolve())
    renderHelp({ removePaste })
    open()
    createLink()
    fireEvent.click(await screen.findByRole("button", { name: "paste-remove-link" }))
    expect(await screen.findByText("paste-link-removed")).toBeInTheDocument()
    expect(removePaste).toHaveBeenCalledWith(LINK.pasteId)
    expect(screen.queryByText(LINK.url)).toBeNull()
    expect(screen.getByRole("button", { name: "paste-create-link" })).toBeInTheDocument()
  })

  it("keeps the link on screen when removing it fails", async () => {
    renderHelp({ removePaste: () => Promise.reject(new PasteError("Network down", null)) })
    open()
    createLink()
    fireEvent.click(await screen.findByRole("button", { name: "paste-remove-link" }))
    expect(await screen.findByText("paste-remove-error")).toBeInTheDocument()
    expect(screen.getByText("Network down")).toBeInTheDocument()
    expect(screen.getByText(LINK.url)).toBeInTheDocument()
  })

  it("shows the host's reason and when to try again, and lets the student retry", async () => {
    const createPaste = vi
      .fn<() => Promise<PasteLink>>()
      .mockRejectedValueOnce(new PasteError("Too many pastes", 42))
      .mockResolvedValueOnce(LINK)
    renderHelp({ createPaste })
    open()
    createLink()
    expect(await screen.findByText("paste-error")).toBeInTheDocument()
    expect(screen.getByText("Too many pastes")).toBeInTheDocument()
    expect(screen.getByText("paste-retry-after")).toBeInTheDocument()

    createLink()
    expect(await screen.findByText(LINK.url)).toBeInTheDocument()
    expect(screen.queryByText("paste-error")).toBeNull()
  })

  it("waits for the answer to be stored before it asks for anything", () => {
    const createPaste = vi.fn()
    renderHelp({ answerSaveStatus: "saving", createPaste })
    open()
    createLink()
    expect(createPaste).not.toHaveBeenCalled()
    expect(screen.getAllByText("paste-saving-code").length).toBeGreaterThan(0)
  })

  it("asks for the answer to be saved again when saving failed", () => {
    const createPaste = vi.fn()
    renderHelp({ answerSaveStatus: "failed", createPaste })
    open()
    createLink()
    expect(createPaste).not.toHaveBeenCalled()
    expect(screen.getAllByText("paste-save-failed").length).toBeGreaterThan(0)
    expect(screen.queryByText("paste-saving-code")).toBeNull()
  })
})
