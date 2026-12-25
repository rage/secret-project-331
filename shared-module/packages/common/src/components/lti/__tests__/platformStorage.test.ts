import { createPlatformStorage, MAX_BYTES, MAX_KEYS } from "../platformStorage"

const TOOL = "https://tool.example.com"

const put = (key: unknown, value: unknown) => ({
  subject: "lti.put_data",
  message_id: "1",
  key,
  value,
})
const get = (key: string) => ({ subject: "lti.get_data", message_id: "2", key })

describe("platform storage", () => {
  it("names the messages it supports", () => {
    const answer = createPlatformStorage()
    expect(answer(TOOL, { subject: "lti.capabilities", message_id: "a" })).toEqual({
      subject: "lti.capabilities.response",
      message_id: "a",
      supported_messages: [
        { subject: "lti.capabilities" },
        { subject: "lti.put_data" },
        { subject: "lti.get_data" },
      ],
    })
  })

  it("keeps, returns and clears a value", () => {
    const answer = createPlatformStorage()
    expect(answer(TOOL, put("state", "abc"))).toEqual({
      subject: "lti.put_data.response",
      message_id: "1",
      key: "state",
      value: "abc",
    })
    expect(answer(TOOL, get("state"))).toEqual({
      subject: "lti.get_data.response",
      message_id: "2",
      key: "state",
      value: "abc",
    })
    for (const empty of [undefined, ""]) {
      expect(answer(TOOL, put("state", empty))).toMatchObject({ key: "state", value: null })
      expect(answer(TOOL, get("state"))).toMatchObject({ error: { code: "key_not_found" } })
      answer(TOOL, put("state", "again"))
    }
    answer(TOOL, put("state", null))
    expect(answer(TOOL, get("state"))).toMatchObject({
      subject: "lti.get_data.response",
      message_id: "2",
      error: { code: "key_not_found" },
    })
  })

  it("keeps the data of origins and of frames apart", () => {
    const answer = createPlatformStorage()
    answer(TOOL, put("state", "abc"))
    expect(answer("https://other.example.com", get("state"))).toMatchObject({
      error: { code: "key_not_found" },
    })
    expect(createPlatformStorage()(TOOL, get("state"))).toMatchObject({
      error: { code: "key_not_found" },
    })
  })

  it("holds the promised amount and no more", () => {
    const answer = createPlatformStorage()
    const value = "a".repeat(MAX_BYTES)
    for (let index = 0; index < MAX_KEYS; index += 1) {
      expect(answer(TOOL, put(`key-${index}`, value))).toMatchObject({ value })
    }
    const exhausted = { error: { code: "storage_exhaustion" } }
    expect(answer(TOOL, put("one-more", "b"))).toMatchObject(exhausted)
    expect(answer(TOOL, put("key-0", `${value}a`))).toMatchObject(exhausted)
    // A key that is already there can still change.
    expect(answer(TOOL, put("key-0", "b"))).toMatchObject({ value: "b" })
  })

  it("refuses keys and values that are not strings", () => {
    const answer = createPlatformStorage()
    for (const message of [put(undefined, "a"), put("", "a"), put("key", { a: 1 })]) {
      expect(answer(TOOL, message)).toMatchObject({ error: { code: "bad_request" } })
    }
  })

  it("leaves other messages alone", () => {
    const answer = createPlatformStorage()
    for (const message of [null, "text", {}, { subject: "lti.frameResize" }]) {
      expect(answer(TOOL, message)).toBeNull()
    }
  })
})
