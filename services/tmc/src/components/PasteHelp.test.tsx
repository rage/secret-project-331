import { fireEvent, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import PasteHelp from "./PasteHelp"

const URL = "https://courses.example/shared-submissions/abc"

const open = () => fireEvent.click(screen.getByRole("button", { name: "need-help" }))

describe("<PasteHelp />", () => {
  it("starts closed and explains the link once opened", () => {
    render(<PasteHelp answerFileId="file-1" createPaste={vi.fn()} />)
    expect(screen.queryByText("paste-description")).toBeNull()
    open()
    expect(screen.getByText("paste-description")).toBeInTheDocument()
  })

  it("creates the link from the stored answer and shows it with a copy button", async () => {
    const createPaste = vi.fn(() => Promise.resolve(URL))
    render(<PasteHelp answerFileId="file-1" createPaste={createPaste} />)
    open()
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(await screen.findByText(URL)).toBeInTheDocument()
    expect(createPaste).toHaveBeenCalledWith(["file-1"])
    expect(screen.getByRole("button", { name: "paste-copy-link" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "paste-create-link" })).toBeNull()
  })

  it("says plainly why the link could not be made, and lets the student try again", async () => {
    const createPaste = vi
      .fn<(files: string[]) => Promise<string>>()
      .mockRejectedValueOnce(new Error("Too many pastes of this exercise; try again later."))
      .mockResolvedValueOnce(URL)
    render(<PasteHelp answerFileId="file-1" createPaste={createPaste} />)
    open()
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(await screen.findByText("paste-error")).toBeInTheDocument()
    expect(
      screen.getByText("Too many pastes of this exercise; try again later."),
    ).toBeInTheDocument()

    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(await screen.findByText(URL)).toBeInTheDocument()
    expect(screen.queryByText("paste-error")).toBeNull()
  })

  it("waits for the answer to be stored before it creates anything", () => {
    const createPaste = vi.fn()
    render(<PasteHelp answerFileId={null} createPaste={createPaste} />)
    open()
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(createPaste).not.toHaveBeenCalled()
    expect(screen.getAllByText("paste-saving-code").length).toBeGreaterThan(0)
  })
})
