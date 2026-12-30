import type { MyCreditRegistrationNotice } from "@/generated/api/types.generated"

import { noticeContentFor } from "../noticeContent"

const notice = (...languages: string[]): MyCreditRegistrationNotice => ({
  id: "00000000-0000-0000-0000-000000000001",
  translations: languages.map((language_code) => ({
    language_code,
    content: `text in ${language_code}`,
  })),
})

describe("noticeContentFor", () => {
  test("picks the UI language", () => {
    expect(noticeContentFor(notice("en", "fi", "sv"), "fi")).toBe("text in fi")
  })

  test("falls back to the primary language of a regional one", () => {
    expect(noticeContentFor(notice("en", "sv"), "sv-FI")).toBe("text in sv")
  })

  test("falls back to English", () => {
    expect(noticeContentFor(notice("fi", "en"), "uk")).toBe("text in en")
  })

  test("falls back to any translation without English", () => {
    expect(noticeContentFor(notice("fi"), "sv")).toBe("text in fi")
  })
})
