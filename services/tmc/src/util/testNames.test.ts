import { describe, expect, it } from "vitest"

import { readableTestName } from "./testNames"

describe("readableTestName", () => {
  it("turns a Python test's class and method into a sentence", () => {
    expect(readableTestName("NimiKahdestiTest: test_1_kysyy_nimea")).toBe(
      "Nimi kahdesti: kysyy nimea",
    )
    expect(readableTestName("LukujenKeskiarvoTest: test_3_heti_nolla")).toBe(
      "Lukujen keskiarvo: heti nolla",
    )
  })

  it("keeps a method name that has no number", () => {
    expect(readableTestName("HymioTest: test_tulostus")).toBe("Hymio: tulostus")
  })

  it("keeps a class name that does not end in Test", () => {
    expect(readableTestName("TestSum: test_adds")).toBe("Test sum: adds")
  })

  it("keeps acronyms in capitals", () => {
    expect(readableTestName("HTTPClientTest: test_get")).toBe("HTTP client: get")
  })

  it("keeps a number that is the whole method name", () => {
    expect(readableTestName("SumTest: test_1")).toBe("Sum: 1")
  })

  it("shows a name of any other shape unchanged", () => {
    for (const name of [
      "TestSum.test_adds",
      "HelloTest: hello",
      "fi.helsinki.HymioTest testTulostus",
      "Test: test_",
      "",
    ]) {
      expect(readableTestName(name)).toBe(name)
    }
  })
})
