import { describe, expect, it } from "vitest"

import { indentationColumns, splitHighlightedLines } from "./highlightedLines"

describe("splitHighlightedLines", () => {
  it("gives one string per line", () => {
    expect(splitHighlightedLines('<span class="k">if</span> x:\n    pass\n')).toEqual([
      '<span class="k">if</span> x:',
      "    pass",
      "",
    ])
  })

  it("closes and reopens a span that a line break cuts", () => {
    expect(splitHighlightedLines('a = <span class="s">"""one\ntwo"""</span>')).toEqual([
      'a = <span class="s">"""one</span>',
      '<span class="s">two"""</span>',
    ])
  })

  it("keeps nested spans balanced across lines", () => {
    expect(splitHighlightedLines('<span class="a"><span class="b">x\ny</span>z</span>')).toEqual([
      '<span class="a"><span class="b">x</span></span>',
      '<span class="a"><span class="b">y</span>z</span>',
    ])
  })

  it("leaves escaped text as it is", () => {
    expect(splitHighlightedLines("a &lt; b")).toEqual(["a &lt; b"])
  })
})

describe("indentationColumns", () => {
  it("counts leading spaces, and a tab as four", () => {
    expect(indentationColumns("    x = 1")).toBe(4)
    expect(indentationColumns("\t  x")).toBe(6)
    expect(indentationColumns("x  ")).toBe(0)
    expect(indentationColumns("")).toBe(0)
  })
})
