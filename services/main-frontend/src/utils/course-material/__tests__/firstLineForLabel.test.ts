import { firstLineForLabel } from "../firstLineForLabel"

describe("firstLineForLabel", () => {
  it("skips blank lines and drops markup", () => {
    expect(firstLineForLabel('\n  \n<a\nhref="x">Output</a> &amp; more\nsecond')).toBe(
      "Output & more",
    )
  })

  it("is empty when no line has text", () => {
    expect(firstLineForLabel("<br>\n  ")).toBe("")
  })

  it("shortens long lines without splitting a character", () => {
    const line = `${"a".repeat(59)}😀😀`
    expect(firstLineForLabel(line)).toBe(`${"a".repeat(59)}😀…`)
  })
})
