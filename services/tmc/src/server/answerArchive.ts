import { createReadStream, promises as fs } from "node:fs"
import path from "node:path"
import { pipeline } from "node:stream/promises"
import { createZstdDecompress } from "node:zlib"

import tar from "tar-stream"
import { temporaryDirectory, temporaryFile } from "tempy"
import { z } from "zod"

import { downloadStream } from "@/lib"
import { wrapRouteHandler } from "@/shared-module/common/errors/wrapRouteHandler"
import type { Compression } from "@/tmc/cli"
import { compressProject, extractProject, LangsError, prepareSubmission } from "@/tmc/langs"
import { badRequest, errorResponse, internalServerError } from "@/util/apiResponse"
import { createLogger } from "@/util/logger"

import { answerCompression } from "./preparedSubmission"

const { log, error } = createLogger("answer-archive")

/** How long one repack may take, waiting for a slot included. The host waits a little longer. */
export const ANSWER_ARCHIVE_TIMEOUT_MS = 30_000

/** Repacks at once in this process, apart from grading's slots so downloads never hold up grading. */
const MAX_CONCURRENT_REPACKS = 2
let runningRepacks = 0
const waitingRepacks: (() => void)[] = []

const answerArchiveRequestSchema = z.looseObject({
  answer: z.looseObject({ name: z.string(), mime: z.string(), download_url: z.string() }),
  public_spec: z.looseObject({ stub_download_url: z.string() }),
  format: z.enum(["zip", "tar.zst"]),
  include_template: z.boolean(),
})

export type AnswerArchiveRequest = z.infer<typeof answerArchiveRequestSchema>

const OUTPUT_COMPRESSION: Record<AnswerArchiveRequest["format"], Compression> = {
  zip: "zip",
  "tar.zst": "zstd",
}

const CONTENT_TYPE: Record<AnswerArchiveRequest["format"], string> = {
  zip: "application/zip",
  "tar.zst": "application/zstd",
}

/** The answer archive holds an entry tmc-langs must not be handed, such as one outside its root. */
export class UnsafeArchiveError extends Error {
  public constructor(entryName: string) {
    super(`The archive has an unsafe entry: ${entryName}`)
    this.name = "UnsafeArchiveError"
  }
}

/**
 * Rejects a `.tar.zst` whose entries are links or name a path outside the archive.
 *
 * tmc-langs writes tar entries without checking their paths, so a `..` or absolute name would land
 * outside the extraction directory. It reads zip entry names safely and writes zip links as plain
 * files, so a zip needs no such check.
 */
export async function assertSafeTarZstdEntries(
  archivePath: string,
  signal?: AbortSignal,
): Promise<void> {
  let unsafeEntry: string | null = null
  const extract = tar.extract()
  extract.on("entry", (header, stream, next) => {
    const isSafeType = header.type === "file" || header.type === "directory"
    const isInside = !header.name.startsWith("/") && !header.name.split("/").includes("..")
    if (unsafeEntry === null && !(isSafeType && isInside)) {
      unsafeEntry = header.name
    }
    stream.on("end", next)
    stream.resume()
  })
  await pipeline(
    createReadStream(archivePath),
    createZstdDecompress(),
    extract,
    signal ? { signal } : {},
  )
  if (unsafeEntry !== null) {
    throw new UnsafeArchiveError(unsafeEntry)
  }
}

/** Runs `repack` once fewer than `MAX_CONCURRENT_REPACKS` others run, unless `signal` aborts first. */
async function withRepackSlot<T>(signal: AbortSignal, repack: () => Promise<T>): Promise<T> {
  if (runningRepacks >= MAX_CONCURRENT_REPACKS) {
    await new Promise<void>((resolve, reject) => {
      const onAbort = () => {
        waitingRepacks.splice(waitingRepacks.indexOf(start), 1)
        reject(signal.reason)
      }
      const start = () => {
        signal.removeEventListener("abort", onAbort)
        resolve()
      }
      waitingRepacks.push(start)
      signal.addEventListener("abort", onAbort, { once: true })
    })
  } else {
    runningRepacks++
  }
  try {
    return await repack()
  } finally {
    const next = waitingRepacks.shift()
    if (next) {
      next()
    } else {
      runningRepacks--
    }
  }
}

/**
 * The answer repacked as the request asks: merged with the exercise template through tmc-langs'
 * prepare-submission, or as the same files in another format.
 *
 * Only the public stub serves as the template, never the repository exercise, which holds the
 * hidden tests.
 */
export async function repackAnswer(
  req: AnswerArchiveRequest,
  signal: AbortSignal,
): Promise<Buffer> {
  const tempPaths: string[] = []
  try {
    const answerPath = temporaryFile()
    const stubPath = temporaryFile()
    tempPaths.push(answerPath, stubPath)
    const downloads = await Promise.allSettled([
      downloadStream(req.answer.download_url, answerPath, ANSWER_ARCHIVE_TIMEOUT_MS),
      req.include_template
        ? downloadStream(req.public_spec.stub_download_url, stubPath, ANSWER_ARCHIVE_TIMEOUT_MS)
        : Promise.resolve(),
    ])
    for (const download of downloads) {
      if (download.status === "rejected") {
        throw download.reason
      }
    }
    signal.throwIfAborted()

    const compression = answerCompression(req.answer)
    if (compression === "zstd") {
      await assertSafeTarZstdEntries(answerPath, signal)
    }
    const outputPath = temporaryFile()
    tempPaths.push(outputPath)
    const outputFormat = OUTPUT_COMPRESSION[req.format]
    if (req.include_template) {
      const stubDir = temporaryDirectory()
      tempPaths.push(stubDir)
      await extractProject(stubPath, stubDir, log, "zstd", false, signal)
      await prepareSubmission(stubDir, outputPath, answerPath, compression, false, log, {
        stubArchive: { path: stubPath, compression: "zstd" },
        outputFormat,
        signal,
      })
    } else {
      const answerRoot = temporaryDirectory()
      tempPaths.push(answerRoot)
      // Naive compression names the archive's top directory after this one.
      const answerDir = path.join(answerRoot, "answer")
      await extractProject(answerPath, answerDir, log, compression, true, signal)
      await compressProject(answerDir, outputPath, outputFormat, true, log, signal)
    }
    return await fs.readFile(outputPath)
  } finally {
    await Promise.allSettled(tempPaths.map((p) => fs.rm(p, { recursive: true, force: true })))
  }
}

async function postImpl(request: Request): Promise<Response> {
  let body: unknown
  try {
    body = await request.json()
  } catch {
    return badRequest("Invalid JSON payload")
  }
  const parsed = answerArchiveRequestSchema.safeParse(body)
  if (!parsed.success) {
    return badRequest("Request was not valid.")
  }
  const req = parsed.data
  const signal = AbortSignal.timeout(ANSWER_ARCHIVE_TIMEOUT_MS)
  try {
    const archive = await withRepackSlot(signal, () => repackAnswer(req, signal))
    return new Response(new Uint8Array(archive), {
      status: 200,
      headers: { "content-type": CONTENT_TYPE[req.format] },
    })
  } catch (e) {
    if (e instanceof UnsafeArchiveError || e instanceof LangsError) {
      return badRequest("The answer archive could not be repacked", e)
    }
    if (signal.aborted) {
      return errorResponse(504, "Repacking the answer took too long", e)
    }
    error("Failed to repack an answer", e)
    return internalServerError("Failed to repack the answer", e)
  }
}

export const handleAnswerArchive = wrapRouteHandler(postImpl, {
  service: "tmc",
  operation: "POST /answer-archive",
})
