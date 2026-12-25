import { formatCustomParameters, parseCustomParameters } from "../ltiCustomParameters"

describe("custom parameters of a tool", () => {
  it("survive being shown and read back", () => {
    const parameters = { level: "1", query: "a=b&c=d", empty: "", padded: " abc " }
    const text = formatCustomParameters(parameters)
    expect(text).toBe("level=1\nquery=a=b&c=d\nempty=\npadded= abc ")
    expect(parseCustomParameters(text)).toEqual(parameters)
  })

  it("may have blank lines and spaces around names, but values stay as written", () => {
    expect(parseCustomParameters("\n level = 1 \n\n")).toEqual({ level: " 1 " })
    expect(parseCustomParameters("")).toEqual({})
  })

  it.each(["level", "=1", "level=1\nnonsense"])("are refused without a name and =: %s", (text) => {
    expect(parseCustomParameters(text)).toBeNull()
  })

  it.each(["level=1\nlevel=2", "level=1\n level =1"])(
    "are refused with a name twice: %s",
    (text) => {
      expect(parseCustomParameters(text)).toBeNull()
    },
  )
})
