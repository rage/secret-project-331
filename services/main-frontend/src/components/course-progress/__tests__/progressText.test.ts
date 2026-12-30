import { createInstance, type TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import en from "@/shared-module/common/locales/en/main-frontend.json"
import fi from "@/shared-module/common/locales/fi/main-frontend.json"

import {
  describeChapterOpening,
  describeChapterOpeningShort,
  describeLockRequirement,
} from "../chapterOpeningText"
import {
  chapterAvailability,
  chapterMeasureValueLabel,
  describeChapterRow,
} from "../chapterRowText"

// Intl separates a Finnish percent sign with a no-break space.
const normalizeSpaces = (text: string) => text.replaceAll(" ", " ")

const translatorFor = (language: "en" | "fi"): TFunction => {
  const instance = createInstance()
  void instance.init({
    lng: language,
    resources: { [language]: { translation: language === "en" ? en : fi } },
    interpolation: { escapeValue: false },
    initAsync: false,
  })
  return instance.t
}

const enT = translatorFor("en")
const fiT = translatorFor("fi")

const chapter = (overrides: Partial<ChapterProgress> = {}): ChapterProgress => ({
  chapter_id: "chapter-2",
  chapter_name: "Loops",
  chapter_number: 2,
  score_given: 3,
  score_maximum: 24,
  attempted_exercises: 2,
  total_exercises: 12,
  score_required: null,
  attempted_required: null,
  meets_requirement: true,
  unlock_points_required: 6,
  unlock_points_percentage: 25,
  meets_unlock_requirement: false,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

describe("chapter opening texts", () => {
  it("explains a closed chapter from the chapter that holds it back", () => {
    expect(describeChapterOpening(chapter(), enT, "en")).toBe(
      "To open this chapter, get at least 6 of the 24 points in chapter 2. You have 3 points.",
    )
    expect(normalizeSpaces(describeChapterOpening(chapter(), fiT, "fi"))).toBe(
      "Tämä luku avautuu, kun sinulla on luvusta 2 vähintään 6 pistettä (24 pisteestä). Sinulla on nyt 3 pistettä.",
    )
  })

  it("has a short form for the chapter grid", () => {
    expect(describeChapterOpeningShort(chapter(), enT, "en")).toBe(
      "Opens when you have 6 of the 24 points in chapter 2. You have 3.",
    )
    expect(describeChapterOpeningShort(chapter(), fiT, "fi")).toBe(
      "Avautuu, kun sinulla on 6 pistettä luvusta 2 (24 pisteestä). Sinulla on nyt 3.",
    )
  })

  it("explains the points needed before a chapter can be marked as done", () => {
    const preview = {
      points_given: 3,
      points_required: 6,
      points_required_percentage: 25,
      meets_points_requirement: false,
    }
    expect(describeLockRequirement(preview, enT, "en")).toEqual({
      isMet: false,
      text: "You can mark this chapter as done when you have at least 25% of its points. That is 6 points. You have 3.",
    })
    expect(
      describeLockRequirement(
        { ...preview, points_given: 6, meets_points_requirement: true },
        fiT,
        "fi",
      ),
    ).toEqual({
      isMet: true,
      text: "Sinulla on tarpeeksi pisteitä, joten voit merkitä luvun tehdyksi.",
    })
    expect(
      describeLockRequirement(
        { ...preview, points_required: null, points_required_percentage: null },
        enT,
        "en",
      ),
    ).toBeNull()
  })
})

describe("describeChapterRow", () => {
  const perChapter = chapter({
    score_given: 7.5,
    score_maximum: 12,
    score_required: 8.4,
    score_required_percentage: 70,
    attempted_exercises: 4,
    total_exercises: 5,
    attempted_required: 4,
    attempted_required_percentage: 80,
    meets_requirement: false,
    pending_review_count: 1,
  })

  it("says each count with 'of', never a slash", () => {
    const row = describeChapterRow(perChapter, "open", null, false, enT, "en")
    expect(row.points.countSentence).toBe("7.5 of 12 points.")
    expect(row.exercises.countSentence).toBe("4 of 5 exercises attempted.")
    expect(
      normalizeSpaces(
        describeChapterRow(perChapter, "open", null, false, fiT, "fi").points.countSentence,
      ),
    ).toBe("7,5 pistettä 12 mahdollisesta.")
  })

  it("says a bar's value as the count and then the requirement", () => {
    const row = describeChapterRow(perChapter, "open", null, false, enT, "en")
    expect(chapterMeasureValueLabel(row.points)).toBe(
      "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
    )
    const noRequirement = describeChapterRow(
      { ...perChapter, score_required: null, score_required_percentage: null },
      "open",
      null,
      false,
      enT,
      "en",
    )
    expect(chapterMeasureValueLabel(noRequirement.points)).toBe("7.5 of 12 points.")
  })

  it("names what is missing and for which requirement", () => {
    const row = describeChapterRow(perChapter, "open", null, false, enT, "en")
    expect(row.stateText).toBe("0.9 more points")
    expect(row.points.requirementSentence).toBe(
      "0.9 more points to meet the 70% completion requirement.",
    )
    expect(row.exercises.requirementSentence).toBe("Meets the 80% completion requirement.")
    expect(row.points.missingUntil).toBe(8.4)
    expect(row.exercises.missingUntil).toBeNull()
    expect(
      describeChapterRow(perChapter, "open", null, true, enT, "en").points.requirementSentence,
    ).toBe("0.9 more points to meet the 70% exam requirement.")
  })

  it("joins both missing measures in the state", () => {
    const row = describeChapterRow(
      {
        ...perChapter,
        score_given: 6,
        score_maximum: 15,
        score_required: 10.5,
        attempted_exercises: 2,
      },
      "open",
      null,
      false,
      enT,
      "en",
    )
    expect(row.stateText).toBe("4.5 more points and 2 more exercises")
  })

  it("explains only the colors the row shows", () => {
    expect(describeChapterRow(perChapter, "open", null, false, enT, "en").key).toEqual([
      { part: "given", text: "you have" },
      { part: "missing", text: "missing from the completion requirement" },
      { part: "rest", text: "the rest of the chapter" },
    ])
    const full = { ...perChapter, score_given: 12, attempted_exercises: 5, meets_requirement: true }
    expect(describeChapterRow(full, "open", null, false, enT, "en").key).toEqual([
      { part: "given", text: "you have" },
    ])
  })

  it("explains a review wait with an icon label and a sentence", () => {
    expect(describeChapterRow(perChapter, "open", null, false, enT, "en").notes).toEqual([
      {
        kind: "pendingReview",
        label: "1 answer waiting for review",
        text: "1 answer waiting for review. Its points count once it has been reviewed.",
      },
    ])
  })

  it("grays a chapter that is not open and says what opens it", () => {
    const gating = chapter({ chapter_number: 3, score_given: 3, unlock_points_required: 12 })
    const row = describeChapterRow(
      { ...perChapter, score_given: 0, attempted_exercises: 0, pending_review_count: 0 },
      "notOpen",
      gating,
      false,
      enT,
      "en",
    )
    expect(row.stateText).toBe("Not open yet")
    expect(row.points.missingUntil).toBeNull()
    expect(row.key).toEqual([{ part: "grayRest", text: "the chapter is not open yet" }])
    expect(row.notes).toEqual([
      {
        kind: "notOpen",
        label: "Not open yet",
        text: "Not open yet. Opens when you have 12 of the 24 points in chapter 3. You have 3.",
      },
    ])
  })

  it("grays a chapter the teacher closed", () => {
    const row = describeChapterRow(
      { ...perChapter, pending_review_count: 0 },
      "closed",
      null,
      false,
      enT,
      "en",
    )
    expect(row.stateText).toBe("Closed by your teacher")
    expect(row.key).toEqual([
      { part: "grayGiven", text: "you have" },
      { part: "grayRest", text: "the chapter is closed" },
    ])
    expect(row.notes).toEqual([
      {
        kind: "closed",
        label: "Closed by your teacher",
        text: "Closed by your teacher. You can't answer its exercises.",
      },
    ])
  })

  it("grays a chapter the student locked, like a closed one, with its own words", () => {
    const row = describeChapterRow(
      { ...perChapter, pending_review_count: 0 },
      "locked",
      null,
      false,
      enT,
      "en",
    )
    expect(row.stateText).toBe("Locked by you")
    expect(row.points.missingUntil).toBeNull()
    expect(row.key).toEqual([
      { part: "grayGiven", text: "you have" },
      { part: "grayRest", text: "the chapter is locked" },
    ])
    expect(row.notes).toEqual([
      {
        kind: "locked",
        label: "Locked by you",
        text: "You locked this chapter. You can't answer its exercises anymore.",
      },
    ])
  })

  it("never says the requirement is met when the server says it is not", () => {
    const row = describeChapterRow(
      { ...perChapter, score_required: null, attempted_required: null, pending_review_count: 0 },
      "open",
      null,
      false,
      enT,
      "en",
    )
    expect(row.stateText).toBe("Completion requirement not met")
  })

  describe("a chapter that is not open", () => {
    beforeEach(() => {
      jest.useFakeTimers().setSystemTime(new Date("2026-12-01T12:00:00Z"))
    })
    afterEach(() => {
      jest.useRealTimers()
    })

    it("treats a chapter as not open before its opening time and says when it opens", () => {
      const upcoming = { ...perChapter, opens_at: "2026-12-24T10:00:00Z", pending_review_count: 0 }
      expect(chapterAvailability(upcoming, "open", new Date())).toBe("notOpen")
      expect(chapterAvailability({ opens_at: "2026-11-01T10:00:00Z" }, "open", new Date())).toBe(
        "open",
      )
      expect(chapterAvailability(upcoming, "closed", new Date())).toBe("closed")
      expect(chapterAvailability(upcoming, "locked", new Date())).toBe("locked")
      const [note] = describeChapterRow(upcoming, "notOpen", null, false, enT, "en").notes
      expect(note?.text).toMatch(
        /^Not open yet\. Opens on 2026-12-24 \d{2}:\d{2}:\d{2} UTC[+-]\d{2}:\d{2}/,
      )
    })

    it("does not give a past opening time", () => {
      const past = { ...perChapter, opens_at: "2026-11-01T10:00:00Z", pending_review_count: 0 }
      const [note] = describeChapterRow(past, "notOpen", null, false, enT, "en").notes
      expect(note?.text).toBe("Not open yet.")
    })

    it("gives no opening time when there is none", () => {
      const undated = { ...perChapter, opens_at: null, pending_review_count: 0 }
      const [note] = describeChapterRow(undated, "notOpen", null, false, enT, "en").notes
      expect(note?.text).toBe("Not open yet.")
    })
  })
})
