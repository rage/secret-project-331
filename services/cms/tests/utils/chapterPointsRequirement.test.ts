import { hasChapterPointsRequirement } from "../../src/utils/chapterPointsRequirement"

const LOCK_PREVIOUS = {
  chapter_locking_enabled: true,
  chapter_unlock_rule: "lock_previous",
} as const
const MODULE = { id: "module-1", chapter_unlock_points_percentage: null }
const CHAPTER = { course_module_id: "module-1", unlock_points_percentage_override: null }

describe("hasChapterPointsRequirement", () => {
  it("is false when the course doesn't lock chapters", () => {
    expect(
      hasChapterPointsRequirement(
        { chapter_locking_enabled: false, chapter_unlock_rule: "points_in_previous" },
        [{ ...MODULE, chapter_unlock_points_percentage: 50 }],
        [CHAPTER],
      ),
    ).toBe(false)
  })

  it("is true whenever chapters open by points", () => {
    expect(
      hasChapterPointsRequirement(
        { chapter_locking_enabled: true, chapter_unlock_rule: "points_in_previous" },
        [],
        [],
      ),
    ).toBe(true)
  })

  it("is true in lock mode when a module asks for points", () => {
    expect(
      hasChapterPointsRequirement(
        LOCK_PREVIOUS,
        [{ ...MODULE, chapter_unlock_points_percentage: 50 }],
        [CHAPTER],
      ),
    ).toBe(true)
  })

  it("is true in lock mode when only a chapter asks for points", () => {
    expect(
      hasChapterPointsRequirement(
        LOCK_PREVIOUS,
        [MODULE],
        [{ ...CHAPTER, unlock_points_percentage_override: 30 }],
      ),
    ).toBe(true)
  })

  it("is false in lock mode when every chapter that asks is exempted with 0", () => {
    expect(
      hasChapterPointsRequirement(
        LOCK_PREVIOUS,
        [{ ...MODULE, chapter_unlock_points_percentage: 50 }],
        [{ ...CHAPTER, unlock_points_percentage_override: 0 }],
      ),
    ).toBe(false)
  })
})
