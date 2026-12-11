import { promises as fs } from "node:fs"
import { zstdCompressSync } from "node:zlib"

import tar from "tar-stream"
import { temporaryFile } from "tempy"

export interface TarEntry {
  name: string
  type?: "file" | "directory" | "symlink" | "link"
  linkname?: string
}

export async function tarZstd(entries: TarEntry[]): Promise<Buffer> {
  const pack = tar.pack()
  const chunks: Buffer[] = []
  pack.on("data", (chunk: unknown) => {
    chunks.push(chunk as Buffer)
  })
  const done = new Promise<void>((resolve) => {
    pack.on("end", resolve)
  })
  for (const entry of entries) {
    const type = entry.type ?? "file"
    const header = entry.linkname === undefined ? { name: entry.name, type } : { ...entry, type }
    if (type === "file") {
      pack.entry(header, "contents")
    } else {
      pack.entry(header)
    }
  }
  pack.finalize()
  await done
  return zstdCompressSync(Buffer.concat(chunks))
}

export async function archiveFile(entries: TarEntry[]): Promise<string> {
  const archivePath = temporaryFile()
  await fs.writeFile(archivePath, await tarZstd(entries))
  return archivePath
}

export const SAFE_ENTRIES: TarEntry[] = [
  { name: "src", type: "directory" },
  { name: "src/main.py" },
  { name: "notes..txt" },
]
