import { isWebUrl } from "../validation"

describe("isWebUrl", () => {
  it.each([" https://tool.example.com/launch ", "http://localhost:3000/launch"])(
    "accepts %s",
    (text) => {
      expect(isWebUrl(text)).toBe(true)
    },
  )

  it.each(["", "ftp://tool.example.com", "javascript:alert(1)", "tool.example.com"])(
    "refuses %s",
    (text) => {
      expect(isWebUrl(text)).toBe(false)
    },
  )
})
