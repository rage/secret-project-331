import { createReadStream } from "node:fs"
import { pipeline } from "node:stream/promises"
import { createZstdDecompress } from "node:zlib"

import tar from "tar-stream"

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
