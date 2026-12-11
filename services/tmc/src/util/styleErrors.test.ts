import { describe, expect, it } from "vitest"

import { styleCheckName, styleErrorExplanation, styleErrorLines } from "./styleErrors"

const error = (source_name: string) => ({ line: 3, column: 7, message: "x", source_name })

describe("styleCheckName", () => {
  it("shortens a checkstyle class name", () => {
    expect(
      styleCheckName("com.puppycrawl.tools.checkstyle.checks.whitespace.WhitespaceAroundCheck"),
    ).toBe("WhitespaceAround")
  })

  it("keeps a code as it is", () => {
    expect(styleCheckName("E225")).toBe("E225")
  })
})

describe("styleErrorExplanation", () => {
  it("explains a known check from either checker", () => {
    expect(styleErrorExplanation(error("E225"))).toEqual({
      checkName: "E225",
      messageKey: "style-operator-spacing",
    })
    expect(
      styleErrorExplanation(
        error("com.puppycrawl.tools.checkstyle.checks.whitespace.WhitespaceAroundCheck"),
      ),
    ).toEqual({ checkName: "WhitespaceAround", messageKey: "style-operator-spacing" })
  })

  it("leaves an unknown check to its English message", () => {
    expect(styleErrorExplanation(error("MagicNumberCheck")).messageKey).toBeNull()
  })
})

describe("styleErrorLines", () => {
  it("collects the cited lines per file", () => {
    const lines = styleErrorLines({
      feedbackKey: "style_check_failed",
      feedbackDetail: null,
      timeLimitSeconds: null,
      run: null,
      validations: {
        strategy: "FAIL",
        validation_errors: { "src/Main.java": [error("A"), { ...error("B"), line: 9 }] },
      },
    })
    expect([...(lines.get("src/Main.java") ?? [])]).toEqual([3, 9])
  })
})
