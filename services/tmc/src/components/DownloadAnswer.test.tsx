import { fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import DownloadAnswer, { answerDownloadUrl, attachmentFileName } from "./DownloadAnswer"

const LINK = "http://host.example/api/v0/files/answers/archive-1"

describe("answerDownloadUrl", () => {
  it("names the format even for tar.zst, which a zip answer must be repacked into", () => {
    expect(answerDownloadUrl(LINK, { format: "tar.zst", includeTemplate: false })).toBe(
      `${LINK}?format=tar.zst`,
    )
  })

  it("asks for a zip with the template", () => {
    expect(answerDownloadUrl(LINK, { format: "zip", includeTemplate: true })).toBe(
      `${LINK}?format=zip&include_template=1`,
    )
  })

  it("keeps a share link's token", () => {
    expect(
      answerDownloadUrl(`${LINK}?share=token`, { format: "tar.zst", includeTemplate: true }),
    ).toBe(`${LINK}?share=token&format=tar.zst&include_template=1`)
  })
})

describe("attachmentFileName", () => {
  it("prefers the UTF-8 name", () => {
    expect(
      attachmentFileName(`attachment; filename="_ty.zip"; filename*=UTF-8''%C3%A4ty%2Ezip`),
    ).toBe("äty.zip")
  })

  it("falls back to the plain name", () => {
    expect(attachmentFileName(`attachment; filename="answer.zip"`)).toBe("answer.zip")
  })

  it("is empty without a header", () => {
    expect(attachmentFileName(null)).toBe("")
  })
})

interface Download {
  href: string
  download: string
}

function clickedDownloads(): Download[] {
  const downloads: Download[] = []
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloads.push({ href: this.href, download: this.download })
  })
  return downloads
}

function respondWith(response: Partial<Response>) {
  const fetchMock = vi.fn(() => Promise.resolve(response as Response))
  vi.stubGlobal("fetch", fetchMock)
  return fetchMock
}

async function chooseAndDownload(choose: () => void = () => {}) {
  fireEvent.click(screen.getByRole("button", { name: "download-answer-files" }))
  const dialog = await screen.findByRole("dialog", { name: "download-dialog-title" })
  choose()
  fireEvent.click(screen.getByRole("button", { name: "download-dialog-button" }))
  return dialog
}

describe("<DownloadAnswer />", () => {
  afterEach(() => {
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  it("follows the host's redirect to the stored archive when nothing is changed", async () => {
    const downloads = clickedDownloads()
    const fetchMock = respondWith({ type: "opaqueredirect", ok: false, status: 0 })
    render(<DownloadAnswer downloadUrl={LINK} />)

    const dialog = await chooseAndDownload(() => {
      expect(screen.getByRole("radio", { name: "download-format-tar-zst" })).toBeChecked()
      expect(screen.getByRole("checkbox", { name: /download-include-template/ })).not.toBeChecked()
    })

    await vi.waitFor(() =>
      expect(downloads).toEqual([{ href: `${LINK}?format=tar.zst`, download: "" }]),
    )
    expect(fetchMock).toHaveBeenCalledWith(`${LINK}?format=tar.zst`, { redirect: "manual" })
    await vi.waitFor(() => expect(dialog).not.toBeInTheDocument())
  })

  it("saves a repacked zip with the template under the host's name", async () => {
    const downloads = clickedDownloads()
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:repacked")
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {})
    const fetchMock = respondWith({
      type: "basic",
      ok: true,
      status: 200,
      headers: new Headers({ "content-disposition": `attachment; filename="answer.zip"` }),
      blob: () => Promise.resolve(new Blob(["zip"])),
    })
    render(<DownloadAnswer downloadUrl={LINK} />)

    await chooseAndDownload(() => {
      fireEvent.click(screen.getByRole("radio", { name: "download-format-zip" }))
      fireEvent.click(screen.getByRole("checkbox", { name: /download-include-template/ }))
    })

    await vi.waitFor(() =>
      expect(downloads).toEqual([{ href: "blob:repacked", download: "answer.zip" }]),
    )
    expect(fetchMock).toHaveBeenCalledWith(`${LINK}?format=zip&include_template=1`, {
      redirect: "manual",
    })
    expect(screen.queryByText("download-failed")).not.toBeInTheDocument()
  })

  it("tells the user when the host refuses, instead of saving the error", async () => {
    const downloads = clickedDownloads()
    respondWith({ type: "basic", ok: false, status: 429 })
    render(<DownloadAnswer downloadUrl={LINK} />)

    await chooseAndDownload()

    expect(await screen.findByText("download-failed")).toBeInTheDocument()
    expect(downloads).toEqual([])
  })
})
