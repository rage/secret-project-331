import { exerciseNumberLabel } from "../exerciseNumbers"

const numbers = [
  { exercise_id: "a", chapter_number: 3, number: 2 },
  { exercise_id: "b", chapter_number: 3, number: 12 },
]

describe("exerciseNumberLabel", () => {
  test("joins the chapter number and the number per chapter", () => {
    expect(exerciseNumberLabel({ exercise_numbering: "per_chapter", numbers }, "b")).toBe("3.12")
  })

  test("shows the bare number course-wide", () => {
    expect(exerciseNumberLabel({ exercise_numbering: "course_wide", numbers }, "a")).toBe("2")
  })

  test("is null when numbering is off, before loading, or for an unnumbered exercise", () => {
    expect(exerciseNumberLabel({ exercise_numbering: "off", numbers }, "a")).toBeNull()
    expect(exerciseNumberLabel(undefined, "a")).toBeNull()
    expect(exerciseNumberLabel({ exercise_numbering: "per_chapter", numbers }, "c")).toBeNull()
  })
})
