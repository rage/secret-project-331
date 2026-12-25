import { contentPickerUrl, parseReturnedContent } from "@/components/lti/returnedContent"

const TYPE = "lti-deep-linking-content"

describe("parseReturnedContent", () => {
  it("reads the links and the tool's message", () => {
    const content = { link_ids: ["a", "b"], message: "Done" }
    expect(parseReturnedContent({ type: TYPE, content })).toEqual({
      linkIds: ["a", "b"],
      message: "Done",
    })
    expect(parseReturnedContent({ type: TYPE, content: { link_ids: [], message: null } })).toEqual({
      linkIds: [],
      message: null,
    })
  })

  it("ignores everything else", () => {
    for (const message of [
      null,
      "text",
      { type: "other", content: { link_ids: [] } },
      { type: TYPE },
      { type: TYPE, content: { link_ids: "a" } },
      { type: TYPE, content: { link_ids: [1] } },
    ]) {
      expect(parseReturnedContent(message)).toBeNull()
    }
  })
})

it("tells the picker what the editor can take", () => {
  expect(contentPickerUrl("http://example.com/pick?course_id=1", "block", true)).toBe(
    "http://example.com/pick?course_id=1&placement=block&accept_multiple=true",
  )
  expect(contentPickerUrl("http://example.com/pick", "exercise", false, "link-1")).toBe(
    "http://example.com/pick?placement=exercise&accept_multiple=false&link_id=link-1",
  )
})
