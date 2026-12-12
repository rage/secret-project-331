// @vitest-environment node
import { promises as fs } from "node:fs"

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { downloadStream } from "@/lib"
import { compressProject, extractProject, LangsError, prepareSubmission } from "@/tmc/langs"

import { type AnswerArchiveRequest, handleAnswerArchive } from "./answerArchive"

vi.mock("@/lib", () => ({ downloadStream: vi.fn() }))

vi.mock("@/tmc/langs", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/tmc/langs")>()
  return {
    LangsError: actual.LangsError,
    extractProject: vi.fn(() => Promise.resolve()),
    compressProject: vi.fn((_dir: string, output: string) =>
      fs.writeFile(output, "converted").then(() => "hash"),
    ),
    prepareSubmission: vi.fn((_clone: string, output: string) =>
      fs.writeFile(output, "merged").then(() => "image"),
    ),
  }
})

const ANSWER_URL = "http://lms/api/v0/files/claimed/answer?download_claim=x"
const STUB_URL = "http://lms/api/v0/files/stub.tar.zst"

function request(overrides: Partial<AnswerArchiveRequest> = {}): Request {
  const body: AnswerArchiveRequest = {
    answer: { name: "answer.tar.zst", mime: "application/zstd", download_url: ANSWER_URL },
    public_spec: { stub_download_url: STUB_URL },
    format: "zip",
    include_template: true,
    ...overrides,
  }
  return new Request("http://tmc/api/answer-archive", {
    method: "POST",
    body: JSON.stringify(body),
  })
}

beforeEach(() => {
  vi.mocked(downloadStream).mockImplementation((_url: string, target: string) =>
    fs.writeFile(target, "archive"),
  )
})

afterEach(() => {
  vi.clearAllMocks()
})

describe("POST /api/answer-archive", () => {
  it("merges the answer into the public stub, never another template", async () => {
    const res = await handleAnswerArchive(request())

    expect(res.status).toBe(200)
    expect(res.headers.get("content-type")).toBe("application/zip")
    expect(Buffer.from(await res.arrayBuffer()).toString()).toBe("merged")
    expect(vi.mocked(downloadStream).mock.calls.map(([url]) => url)).toEqual([ANSWER_URL, STUB_URL])
    const [clonePath, , answerPath, answerCompression, naive, , options] =
      vi.mocked(prepareSubmission).mock.calls[0] ?? []
    const [stubPath, stubDir] = vi.mocked(extractProject).mock.calls[0] ?? []
    expect(clonePath).toBe(stubDir)
    expect(options?.stubArchive).toEqual({ path: stubPath, compression: "zstd" })
    expect(options?.outputFormat).toBe("zip")
    expect(answerPath).not.toBe(stubPath)
    expect(answerCompression).toBe("zstd")
    expect(naive).toBe(false)
  })

  it("converts the answer alone without fetching the template", async () => {
    const res = await handleAnswerArchive(request({ include_template: false }))

    expect(res.status).toBe(200)
    expect(Buffer.from(await res.arrayBuffer()).toString()).toBe("converted")
    expect(vi.mocked(downloadStream).mock.calls.map(([url]) => url)).toEqual([ANSWER_URL])
    expect(prepareSubmission).not.toHaveBeenCalled()
    expect(vi.mocked(compressProject).mock.calls[0]?.[2]).toBe("zip")
  })

  it("refuses an answer that tmc-langs rejects as unsafe", async () => {
    vi.mocked(prepareSubmission).mockRejectedValue(
      new LangsError("x", ["Caused by: Unsafe archive entry ../escaped.txt"]),
    )

    const res = await handleAnswerArchive(request())

    expect(res.status).toBe(400)
  })

  it("converts the answer of a task without a public spec", async () => {
    const res = await handleAnswerArchive(request({ public_spec: null, include_template: false }))

    expect(res.status).toBe(200)
  })

  it("refuses the template for a task without a public spec", async () => {
    const res = await handleAnswerArchive(request({ public_spec: null }))

    expect(res.status).toBe(400)
    expect(downloadStream).not.toHaveBeenCalled()
  })

  it("rejects a public spec without a stub", async () => {
    const res = await handleAnswerArchive(request({ public_spec: {} as never }))

    expect(res.status).toBe(400)
    expect(downloadStream).not.toHaveBeenCalled()
  })

  it("repacks at most two answers at once", async () => {
    const releases: (() => void)[] = []
    vi.mocked(prepareSubmission).mockImplementation(
      (_clone, output) =>
        new Promise((resolve) => {
          releases.push(() => {
            void fs.writeFile(output, "merged").then(() => resolve("image"))
          })
        }),
    )

    const responses = [1, 2, 3].map(() => handleAnswerArchive(request()))
    await vi.waitFor(() => expect(prepareSubmission).toHaveBeenCalledTimes(2))
    await new Promise((resolve) => {
      setTimeout(resolve, 50)
    })
    expect(prepareSubmission).toHaveBeenCalledTimes(2)

    releases[0]?.()
    await vi.waitFor(() => expect(prepareSubmission).toHaveBeenCalledTimes(3))
    releases[1]?.()
    releases[2]?.()
    const statuses = (await Promise.all(responses)).map((res) => res.status)
    expect(statuses).toEqual([200, 200, 200])
  })
})
