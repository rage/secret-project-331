import { fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import DownloadAnswer, { answerDownloadUrl } from "./DownloadAnswer"

const LINK = "http://host.example/api/v0/files/answers/archive-1"

describe("answerDownloadUrl", () => {
  it("is the plain link for the stored tar.zst without the template", () => {
    expect(answerDownloadUrl(LINK, { format: "tar.zst", includeTemplate: false })).toBe(LINK)
  })

  it("asks for a zip with the template", () => {
    expect(answerDownloadUrl(LINK, { format: "zip", includeTemplate: true })).toBe(
      `${LINK}?format=zip&include_template=1`,
    )
  })

  it("keeps a share link's token", () => {
    expect(
      answerDownloadUrl(`${LINK}?share=token`, { format: "tar.zst", includeTemplate: true }),
    ).toBe(`${LINK}?share=token&include_template=1`)
  })
})

function downloadedHrefs(): string[] {
  const hrefs: string[] = []
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    hrefs.push(this.href)
  })
  return hrefs
}

describe("<DownloadAnswer />", () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it("downloads the stored archive when nothing is changed", async () => {
    const hrefs = downloadedHrefs()
    render(<DownloadAnswer downloadUrl={LINK} />)

    fireEvent.click(screen.getByRole("button", { name: "download-answer-files" }))
    const dialog = await screen.findByRole("dialog", { name: "download-dialog-title" })
    expect(screen.getByRole("radio", { name: "download-format-tar-zst" })).toBeChecked()
    expect(screen.getByRole("checkbox", { name: /download-include-template/ })).not.toBeChecked()
    fireEvent.click(screen.getByRole("button", { name: "download-dialog-button" }))

    await vi.waitFor(() => expect(hrefs).toEqual([LINK]))
    await vi.waitFor(() => expect(dialog).not.toBeInTheDocument())
  })

  it("downloads a zip with the template when chosen", async () => {
    const hrefs = downloadedHrefs()
    render(<DownloadAnswer downloadUrl={LINK} />)

    fireEvent.click(screen.getByRole("button", { name: "download-answer-files" }))
    await screen.findByRole("dialog", { name: "download-dialog-title" })
    fireEvent.click(screen.getByRole("radio", { name: "download-format-zip" }))
    fireEvent.click(screen.getByRole("checkbox", { name: /download-include-template/ }))
    fireEvent.click(screen.getByRole("button", { name: "download-dialog-button" }))

    await vi.waitFor(() => expect(hrefs).toEqual([`${LINK}?format=zip&include_template=1`]))
  })
})
