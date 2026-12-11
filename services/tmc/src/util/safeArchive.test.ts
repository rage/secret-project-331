// @vitest-environment node
import { describe, expect, it } from "vitest"

import { archiveFile, SAFE_ENTRIES, type TarEntry } from "@/test/tarZstd"

import { assertSafeTarZstdEntries, UnsafeArchiveError } from "./safeArchive"

describe("assertSafeTarZstdEntries", () => {
  it("accepts plain files and directories", async () => {
    await expect(assertSafeTarZstdEntries(await archiveFile(SAFE_ENTRIES))).resolves.toBe(undefined)
  })

  it.each<[string, TarEntry]>([
    ["a parent reference", { name: "src/../../escaped.txt" }],
    ["a leading parent reference", { name: "../escaped.txt" }],
    ["an absolute path", { name: "/tmp/escaped.txt" }],
    ["a symlink", { name: "src/link", type: "symlink", linkname: "/etc/passwd" }],
    ["a hard link", { name: "src/link", type: "link", linkname: "src/main.py" }],
  ])("rejects %s", async (_case, entry) => {
    const archivePath = await archiveFile([...SAFE_ENTRIES, entry])
    await expect(assertSafeTarZstdEntries(archivePath)).rejects.toBeInstanceOf(UnsafeArchiveError)
  })
})
