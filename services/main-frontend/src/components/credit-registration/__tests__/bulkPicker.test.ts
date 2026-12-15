import { bulkListQuery, bulkPickerFilterFrom, bulkPickerHref } from "../admin/bulkPicker"

describe("the bulk picker's list query", () => {
  test("a Needs attention phase asks for that section, not every counted row in the phase", () => {
    const query = bulkListQuery({ needsAttention: true, phase: "registering" }, 50)
    expect(query).toMatchObject({ attention_phase: "registering", include_superseded: true })
    expect(query).not.toHaveProperty("needs_attention")
    expect(query).not.toHaveProperty("phase")
  })

  test("a Sisu problem on a code in Needs attention asks for that problem's group", () => {
    const query = bulkListQuery(
      { needsAttention: true, sisuCheck: "course_unit_not_active", sisuCourseCode: "TKT10001" },
      50,
    )
    expect(query).toMatchObject({
      attention_sisu_check: "course_unit_not_active",
      attention_sisu_course_code: "TKT10001",
    })
    expect(query).not.toHaveProperty("needs_attention")
    expect(query).not.toHaveProperty("sisu_check")
  })

  test("without Needs attention the filters narrow the ledger as they are", () => {
    const query = bulkListQuery({ phase: "registering", sisuCheck: "course_unit_not_active" }, 50)
    expect(query).toMatchObject({ phase: ["registering"], sisu_check: "course_unit_not_active" })
    expect(query).not.toHaveProperty("attention_phase")
    expect(query).not.toHaveProperty("include_superseded")
  })

  test("the reacted chip narrows the section to the rows it shows", () => {
    expect(
      bulkListQuery({ needsAttention: true, phase: "registering", reacted: false }, 50),
    ).toMatchObject({
      attention_phase: "registering",
      attention_reacted: false,
    })
    expect(bulkListQuery({ needsAttention: true, phase: "registering" }, 50)).not.toHaveProperty(
      "attention_reacted",
    )
  })
})

describe("the bulk picker's link", () => {
  test.each([true, false])("carries reacted = %s through the URL", (reacted) => {
    const href = bulkPickerHref({ needsAttention: true, phase: "registering", reacted })
    const params = new URL(href, "https://example.com").searchParams
    expect(bulkPickerFilterFrom((name) => params.get(name) ?? undefined)).toEqual({
      needsAttention: true,
      phase: "registering",
      reacted,
    })
  })

  test("leaves reacted out when the chip is off", () => {
    expect(bulkPickerHref({ needsAttention: true, phase: "registering" })).not.toContain("reacted")
  })
})
