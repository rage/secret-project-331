// @vitest-environment node
import { existsSync, promises as fs } from "node:fs"

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { downloadStream } from "@/lib"
import { SAFE_ENTRIES, tarZstd } from "@/test/tarZstd"
import { extractProject, prepareSubmission } from "@/tmc/langs"
import { UnsafeArchiveError } from "@/util/safeArchive"

import { TemplateError, withPreparedSubmission } from "./preparedSubmission"

vi.mock("@/lib", () => ({ downloadStream: vi.fn(() => Promise.resolve()) }))

let templateExistedWhenRead: boolean | null = null
vi.mock("@/tmc/langs", () => ({
  extractProject: vi.fn(() => Promise.resolve()),
  fastAvailablePoints: vi.fn(() => Promise.reject(new Error("no points"))),
  getTestsTimeoutMs: vi.fn(
    (templatePath: string) =>
      new Promise((resolve) => {
        setTimeout(() => {
          templateExistedWhenRead = existsSync(templatePath)
          resolve(1000)
        }, 50)
      }),
  ),
  prepareSubmission: vi.fn(),
}))

const SOURCE = {
  answer: { name: "answer.tar.zst", mime: "application/zstd", downloadUrl: "http://lms/a" },
  templateDownloadUrl: "http://lms/t",
}

describe("withPreparedSubmission", () => {
  let answer: Buffer

  beforeEach(async () => {
    answer = await tarZstd(SAFE_ENTRIES)
    vi.mocked(downloadStream).mockImplementation((url, target) =>
      url === SOURCE.answer.downloadUrl ? fs.writeFile(target, answer) : Promise.resolve(),
    )
  })

  afterEach(() => {
    vi.clearAllMocks()
  })

  it("rejects an answer with an entry outside its root before tmc-langs sees anything", async () => {
    answer = await tarZstd([...SAFE_ENTRIES, { name: "../escaped.txt" }])
    const run = vi.fn(() => Promise.resolve())

    await expect(withPreparedSubmission(SOURCE, run)).rejects.toBeInstanceOf(UnsafeArchiveError)
    expect(extractProject).not.toHaveBeenCalled()
    expect(prepareSubmission).not.toHaveBeenCalled()
    expect(run).not.toHaveBeenCalled()
  })

  it("keeps the template until both of its reads settle", async () => {
    await expect(withPreparedSubmission(SOURCE, () => Promise.resolve())).rejects.toBeInstanceOf(
      TemplateError,
    )
    expect(templateExistedWhenRead).toBe(true)
  })
})
