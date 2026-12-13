/** A course's exercise numbers as the course material and CMS APIs return them. */
export interface CourseExerciseNumbersLike {
  exercise_numbering: "per_chapter" | "course_wide" | "off"
  numbers: readonly { exercise_id: string; chapter_number: number; number: number }[]
}

/**
 * The exercise's number as people read it, `3.2` per chapter or `17` course-wide, or null when the
 * course numbers no exercises or this one has no number.
 */
export function exerciseNumberLabel(
  numbers: CourseExerciseNumbersLike | undefined,
  exerciseId: string,
): string | null {
  if (!numbers || numbers.exercise_numbering === "off") {
    return null
  }
  const found = numbers.numbers.find((n) => n.exercise_id === exerciseId)
  if (!found) {
    return null
  }
  return numbers.exercise_numbering === "per_chapter"
    ? `${found.chapter_number}.${found.number}`
    : String(found.number)
}

/**
 * Orders exercises on one page the way the numbering does: by position on the page, ties by id.
 * Must match the backend's `exercise_numbers` query, or a list shows numbers out of order.
 */
export function compareExercisesOnPage(
  a: { order_number: number; id: string },
  b: { order_number: number; id: string },
): number {
  if (a.order_number !== b.order_number) {
    return a.order_number - b.order_number
  }
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0
}
