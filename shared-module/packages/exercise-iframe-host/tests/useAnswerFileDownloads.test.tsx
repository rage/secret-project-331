"use client"

import { fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react"

import type { ViewSubmissionIframeState } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

import type { ExerciseDialogApi } from "../src/exerciseDialogApi"
import useAnswerFileDownloads, {
  answerDownloadUrlFor,
  answerFileDownloadUrl,
  attachmentFileName,
} from "../src/useAnswerFileDownloads"

const LINK = "http://host.example/api/v0/files/answers/archive-1"

const viewState = (downloadUrl: string | null = LINK): ViewSubmissionIframeState => ({
  view_type: "view-submission",
  exercise_task_id: "task",
  user_information: { pseudonymous_id: "user", signed_in: true },
  data: {
    grading: null,
    user_answer: null,
    user_answer_files: [
      {
        id: "archive-1",
        url: "http://files.example/a",
        ...(downloadUrl !== null && { download_url: downloadUrl }),
        name: "a.zip",
        mime: "",
      },
    ],
    public_spec: null,
    model_solution_spec: null,
  },
})

describe("answerDownloadUrlFor", () => {
  it("names the format even for tar.zst, which a zip answer must be repacked into", () => {
    expect(answerDownloadUrlFor(LINK, { format: "tar.zst", includeTemplate: false })).toBe(
      `${LINK}?format=tar.zst`,
    )
  })

  it("keeps a share link's token", () => {
    expect(
      answerDownloadUrlFor(`${LINK}?share=token`, { format: "zip", includeTemplate: true }),
    ).toBe(`${LINK}?share=token&format=zip&include_template=1`)
  })

  it("asks for the stored file when there is nothing to choose", () => {
    expect(answerDownloadUrlFor(LINK, { format: null, includeTemplate: false })).toBe(LINK)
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

describe("answerFileDownloadUrl", () => {
  it("finds the link of a file the iframe was given", () => {
    expect(answerFileDownloadUrl(viewState(), "archive-1")).toBe(LINK)
  })

  it("has none for another file, or one the viewer may not download", () => {
    expect(answerFileDownloadUrl(viewState(), "other")).toBeNull()
    expect(answerFileDownloadUrl(viewState(null), "archive-1")).toBeNull()
    expect(answerFileDownloadUrl(null, "archive-1")).toBeNull()
  })
})

interface Download {
  href: string
  download: string
}

function clickedDownloads(): Download[] {
  const downloads: Download[] = []
  jest.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloads.push({ href: this.href, download: this.download })
  })
  return downloads
}

function respondWith(response: Partial<Response>) {
  const fetchMock = jest.fn(() => Promise.resolve(response as Response))
  jest.stubGlobal("fetch", fetchMock)
  return fetchMock
}

/** A dialog API whose confirm renders the request's body, lets `choose` act on it and confirms. */
function dialogChoosing(choose: () => void = () => {}) {
  const dialog = {
    alert: jest.fn(() => Promise.resolve()),
    confirm: jest.fn((request: Parameters<ExerciseDialogApi["confirm"]>[0]) => {
      if (typeof request !== "string") {
        render(<div>{request.message}</div>)
      }
      choose()
      return Promise.resolve(true)
    }),
  }
  return dialog
}

describe("useAnswerFileDownloads", () => {
  afterEach(() => {
    jest.restoreAllMocks()
    jest.unstubAllGlobals()
  })

  it("ignores a file the iframe was not given", () => {
    const fetchMock = respondWith({ ok: true })
    const dialog = dialogChoosing()
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))

    result.current({ message: "download-answer-file", fileId: "other", formats: ["zip"] })

    expect(dialog.confirm).not.toHaveBeenCalled()
    expect(fetchMock).not.toHaveBeenCalled()
  })

  it("follows the host's redirect to the stored archive when nothing is changed", async () => {
    const downloads = clickedDownloads()
    const fetchMock = respondWith({ type: "opaqueredirect", ok: false, status: 0 })
    const dialog = dialogChoosing(() => {
      expect(screen.getByRole("radio", { name: "download-answer-format-tar-zst" })).toBeChecked()
      expect(
        screen.getByRole("checkbox", { name: "download-answer-include-template" }),
      ).not.toBeChecked()
    })
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))

    result.current({
      message: "download-answer-file",
      fileId: "archive-1",
      formats: ["tar.zst", "zip"],
      canIncludeTemplate: true,
    })

    await waitFor(() =>
      expect(downloads).toEqual([{ href: `${LINK}?format=tar.zst`, download: "" }]),
    )
    expect(fetchMock).toHaveBeenCalledWith(`${LINK}?format=tar.zst`, { redirect: "manual" })
  })

  it("saves a repacked zip with the template under the host's name", async () => {
    const downloads = clickedDownloads()
    jest.spyOn(URL, "createObjectURL").mockReturnValue("blob:repacked")
    jest.spyOn(URL, "revokeObjectURL").mockImplementation(() => {})
    const fetchMock = respondWith(
      new Response("zip", {
        headers: { "content-disposition": `attachment; filename="answer.zip"` },
      }),
    )
    const dialog = dialogChoosing(() => {
      fireEvent.click(screen.getByRole("radio", { name: "download-answer-format-zip" }))
      fireEvent.click(screen.getByRole("checkbox", { name: "download-answer-include-template" }))
    })
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))

    result.current({
      message: "download-answer-file",
      fileId: "archive-1",
      formats: ["tar.zst", "zip"],
      canIncludeTemplate: true,
    })

    await waitFor(() =>
      expect(downloads).toEqual([{ href: "blob:repacked", download: "answer.zip" }]),
    )
    expect(fetchMock).toHaveBeenCalledWith(`${LINK}?format=zip&include_template=1`, {
      redirect: "manual",
    })
    expect(dialog.alert).not.toHaveBeenCalled()
  })

  it("downloads without asking when there is nothing to choose", async () => {
    const downloads = clickedDownloads()
    respondWith({ type: "opaqueredirect", ok: false, status: 0 })
    const dialog = dialogChoosing()
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))

    result.current({ message: "download-answer-file", fileId: "archive-1" })

    await waitFor(() => expect(downloads).toEqual([{ href: LINK, download: "" }]))
    expect(dialog.confirm).not.toHaveBeenCalled()
  })

  it("ignores a repeat request while the file is still downloading", async () => {
    let respond: ((response: Response) => void) | undefined
    const fetchMock = jest.fn(
      () =>
        new Promise<Response>((resolve) => {
          respond = resolve
        }),
    )
    jest.stubGlobal("fetch", fetchMock)
    const downloads = clickedDownloads()
    const dialog = dialogChoosing()
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))
    const request = { message: "download-answer-file", fileId: "archive-1" } as const

    result.current(request)
    result.current(request)
    respond?.({ type: "opaqueredirect", ok: false, status: 0 } as Response)
    await waitFor(() => expect(downloads).toHaveLength(1))
    expect(fetchMock).toHaveBeenCalledTimes(1)

    result.current(request)
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2))
  })

  it("tells the user when the host refuses, instead of saving the error", async () => {
    const downloads = clickedDownloads()
    respondWith({ type: "basic", ok: false, status: 429 })
    const dialog = dialogChoosing()
    const { result } = renderHook(() => useAnswerFileDownloads(dialog, () => viewState()))

    result.current({ message: "download-answer-file", fileId: "archive-1", formats: ["zip"] })

    await waitFor(() =>
      expect(dialog.alert).toHaveBeenCalledWith({
        title: "download-answer-title",
        message: "download-answer-failed",
      }),
    )
    expect(downloads).toEqual([])
  })
})
