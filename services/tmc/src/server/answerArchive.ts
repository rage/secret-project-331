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
import { createSlotLimiter } from "@/util/slotLimiter"

import { answerCompression } from "./preparedSubmission"

const { log, error } = createLogger("answer-archive")

/** How long one repack may take, waiting for a slot included. The host waits a little longer. */
export const ANSWER_ARCHIVE_TIMEOUT_MS = 30_000

/** Limits repacks apart from gradings, so downloads never hold up grading. */
const withRepackSlot = createSlotLimiter(2)

const answerArchiveRequestSchema = z
  .looseObject({
    answer: z.looseObject({ name: z.string(), mime: z.string(), download_url: z.string() }),
    public_spec: z.looseObject({ stub_download_url: z.string() }).nullable(),
    format: z.enum(["zip", "tar.zst"]),
    include_template: z.boolean(),
  })
  .refine((req) => !req.include_template || req.public_spec !== null)

export type AnswerArchiveRequest = z.infer<typeof answerArchiveRequestSchema>

const OUTPUT_FORMATS: Record<
  AnswerArchiveRequest["format"],
  { compression: Compression; contentType: string }
> = {
  zip: { compression: "zip", contentType: "application/zip" },
  "tar.zst": { compression: "zstd", contentType: "application/zstd" },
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
    const stubUrl = req.include_template ? req.public_spec?.stub_download_url : undefined
    const downloads = await Promise.allSettled([
      downloadStream(req.answer.download_url, answerPath, ANSWER_ARCHIVE_TIMEOUT_MS),
      stubUrl === undefined
        ? Promise.resolve()
        : downloadStream(stubUrl, stubPath, ANSWER_ARCHIVE_TIMEOUT_MS),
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
    const outputFormat = OUTPUT_FORMATS[req.format].compression
    if (stubUrl !== undefined) {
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
    const archive = await withRepackSlot(() => repackAnswer(req, signal), signal)
    return new Response(new Uint8Array(archive), {
      status: 200,
      headers: { "content-type": OUTPUT_FORMATS[req.format].contentType },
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
