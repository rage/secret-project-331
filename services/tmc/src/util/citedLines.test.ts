import { describe, expect, it } from "vitest"

import { linesByFilepath } from "./citedLines"

describe("linesByFilepath", () => {
  const lines = new Set([3])

  it("prefers the exact path, then the longest suffix, and gives one path to one file", () => {
    const filepaths = ["a/main.py", "main.py", "b/main.py"]
    expect(linesByFilepath(new Map([["main.py", lines]]), filepaths)).toEqual(
      new Map([["main.py", lines]]),
    )
    expect(linesByFilepath(new Map([["src/b/main.py", lines]]), filepaths)).toEqual(
      new Map([["b/main.py", lines]]),
    )
  })

  it("ignores a path that only shares a file name ending", () => {
    expect(linesByFilepath(new Map([["main.py", lines]]), ["domain.py"])).toEqual(new Map())
  })
})
