"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { JsonViewer, tokenizeJson } from "../src/components/JsonViewer"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("tokenizeJson", () => {
  test("tells keys from string values and classifies the rest", () => {
    const tokens = tokenizeJson('{"id": "hy-1", "n": -1.5e2, "ok": true, "x": null}')
      .filter((token) => token.kind !== "plain")
      .map((token) => `${token.kind}:${token.text}`)
    expect(tokens).toEqual([
      "punctuation:{",
      'key:"id"',
      "punctuation::",
      'string:"hy-1"',
      "punctuation:,",
      'key:"n"',
      "punctuation::",
      "number:-1.5e2",
      "punctuation:,",
      'key:"ok"',
      "punctuation::",
      "literal:true",
      "punctuation:,",
      'key:"x"',
      "punctuation::",
      "literal:null",
      "punctuation:}",
    ])
  })

  test("keeps escaped quotes inside a string", () => {
    expect(tokenizeJson('"a \\"b\\" c"')).toEqual([{ kind: "string", text: '"a \\"b\\" c"' }])
  })

  test("never drops characters of malformed input", () => {
    const text = '{"open": tru, oops "unterminated'
    expect(
      tokenizeJson(text)
        .map((token) => token.text)
        .join(""),
    ).toBe(text)
  })
})

describe("JsonViewer", () => {
  test("pretty-prints a value and copies the shown text", async () => {
    const user = userEvent.setup()
    const writeText = jest.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true })
    const { container } = renderUi(
      <JsonViewer value={{ id: "hy-CUR-1", flowState: "PUBLISHED" }} />,
    )

    const shown = '{\n  "id": "hy-CUR-1",\n  "flowState": "PUBLISHED"\n}'
    expect(container.querySelector("pre")?.textContent).toBe(shown)

    await user.tab()
    expect(screen.getByRole("button", { name: "Copy JSON" })).toHaveFocus()
    await user.keyboard("{Enter}")
    expect(writeText).toHaveBeenCalledWith(shown)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("shows text as given and stays out of the tab order unless it scrolls", () => {
    const { container, rerender } = renderUi(<JsonViewer text='{"a":1}' />)
    const pre = container.querySelector("pre")
    expect(pre?.textContent).toBe('{"a":1}')
    expect(pre).not.toHaveAttribute("tabindex")

    rerender(<JsonViewer text='{"a":1}' maxHeight="20rem" label="Document" />)
    expect(container.querySelector("pre")).toHaveAttribute("tabindex", "0")
    expect(screen.getByRole("region", { name: "Document" })).toBeInTheDocument()
  })
})
