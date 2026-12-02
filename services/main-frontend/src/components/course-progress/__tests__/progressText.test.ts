import { createInstance, type TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import en from "@/shared-module/common/locales/en/main-frontend.json"
import fi from "@/shared-module/common/locales/fi/main-frontend.json"

import {
  describeChapterOpening,
  describeChapterOpeningShort,
  describeLockRequirement,
  describeUnlockHint,
} from "../chapterOpeningText"
import {
  describeChapterRequirement,
  describeModuleChapterRequirement,
  formatPercentage,
} from "../progressText"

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
  meets_unlock_requirement: false,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

describe("formatPercentage", () => {
  it("writes the percent sign as each language does", () => {
    expect(formatPercentage(25, "en")).toBe("25%")
    expect(normalizeSpaces(formatPercentage(25, "fi"))).toBe("25 %")
  })
})

describe("describeChapterRequirement", () => {
  it("says a met requirement in a few words", () => {
    expect(describeChapterRequirement(chapter(), enT, "en")).toEqual({
      isMet: true,
      texts: ["Requirement met"],
    })
    expect(describeChapterRequirement(chapter(), fiT, "fi").texts).toEqual(["Vaatimus täyttyy"])
  })

  it("names only the unmet parts, with the numbers", () => {
    const unmet = chapter({
      meets_requirement: false,
      score_given: 12,
      score_maximum: 40,
      score_required: 10,
      attempted_exercises: 3,
      total_exercises: 12,
      attempted_required: 6,
    })
    expect(describeChapterRequirement(unmet, enT, "en").texts).toEqual([
      "3 of 12 exercises attempted. 6 needed.",
    ])
    expect(describeChapterRequirement({ ...unmet, score_given: 4 }, fiT, "fi").texts).toEqual([
      "4/40 pistettä. Vaaditaan 10.",
      "Yritetty 3/12 tehtävää. Vaaditaan 6.",
    ])
  })
})

describe("describeModuleChapterRequirement", () => {
  it("states the percentages for passing and for the exam", () => {
    const both = {
      chapter_points_percentage_threshold: 25,
      chapter_exercises_attempted_percentage_threshold: 50,
    }
    expect(describeModuleChapterRequirement(both, enT, "en", false)).toBe(
      "To pass, you need at least 25% of the points and 50% of the exercises attempted in every chapter that has exercises.",
    )
    expect(
      normalizeSpaces(
        describeModuleChapterRequirement(
          { ...both, chapter_exercises_attempted_percentage_threshold: null },
          fiT,
          "fi",
          true,
        ) ?? "",
      ),
    ).toBe(
      "Pääset tenttiin, kun sinulla on vähintään 25 % pisteistä jokaisesta luvusta, jossa on tehtäviä.",
    )
  })

  it("says nothing without percentages", () => {
    expect(
      describeModuleChapterRequirement(
        {
          chapter_points_percentage_threshold: null,
          chapter_exercises_attempted_percentage_threshold: null,
        },
        enT,
        "en",
        false,
      ),
    ).toBeNull()
  })
})

describe("chapter opening texts", () => {
  it("explains a closed chapter from the chapter that holds it back", () => {
    expect(describeChapterOpening(chapter(), enT, "en")).toBe(
      "To open this chapter, get at least 25% of the points in chapter 2. That is 6 of its 24 points. You have 3 points.",
    )
    expect(normalizeSpaces(describeChapterOpening(chapter(), fiT, "fi"))).toBe(
      "Tämä luku avautuu, kun sinulla on vähintään 25 % luvun 2 pisteistä. Se on 6 pistettä luvun 24 pisteestä. Sinulla on nyt 3 pistettä.",
    )
  })

  it("has a short form for the chapter grid", () => {
    expect(describeChapterOpeningShort(chapter(), enT, "en")).toBe(
      "Opens when you have 6 points in chapter 2. You have 3.",
    )
    expect(describeChapterOpeningShort(chapter(), fiT, "fi")).toBe(
      "Avautuu, kun sinulla on 6 pistettä luvusta 2. Sinulla on nyt 3.",
    )
  })

  it("tells how many more points open the next chapter", () => {
    const opened = chapter({ chapter_number: 3 })
    expect(describeUnlockHint(chapter(), opened, enT, "en")).toBe(
      "Get 3 more points in this chapter to open chapter 3.",
    )
    expect(describeUnlockHint(chapter(), opened, fiT, "fi")).toBe(
      "Kun saat tästä luvusta vielä 3 pistettä, luku 3 avautuu.",
    )
    expect(describeUnlockHint(chapter({ score_given: 5.5 }), null, enT, "en")).toBe(
      "Get 0.5 more points in this chapter to open the next chapter.",
    )
  })

  it("says the next chapter is open once there are enough points", () => {
    const met = chapter({ score_given: 6, meets_unlock_requirement: true })
    expect(describeUnlockHint(met, chapter({ chapter_number: 3 }), enT, "en")).toBe(
      "You have enough points to open chapter 3. You can still answer the exercises in this chapter.",
    )
    expect(
      describeUnlockHint(chapter({ unlock_points_required: null }), null, enT, "en"),
    ).toBeNull()
  })

  it("explains the points needed before a chapter can be marked as done", () => {
    const preview = { points_given: 3, points_maximum: 24, points_required: 6 }
    expect(describeLockRequirement(preview, enT, "en")).toEqual({
      isMet: false,
      text: "You can mark this chapter as done when you have at least 25% of its points. That is 6 points. You have 3.",
    })
    expect(describeLockRequirement({ ...preview, points_given: 6 }, fiT, "fi")).toEqual({
      isMet: true,
      text: "Sinulla on tarpeeksi pisteitä, joten voit merkitä luvun tehdyksi.",
    })
    expect(describeLockRequirement({ ...preview, points_required: null }, enT, "en")).toBeNull()
  })
})
