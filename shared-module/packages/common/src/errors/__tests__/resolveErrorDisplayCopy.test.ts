import type { TFunction } from "i18next"

import { normalizeErrorForDisplay } from "../normalizeErrorForDisplay"
import { resolveErrorDisplayCopy } from "../resolveErrorDisplayCopy"

const translations: Record<string, string> = {
  "error-message-key.validation_error_with_metadata.title": "Invalid input",
  "error-message-key.validation_error_with_metadata.message":
    "Please check the highlighted content and try again.",
  "error-message-key.chapter_not_open_yet.title": "Chapter is closed",
  "error-message-key.chapter_not_open_yet.message": "This chapter is not open yet.",
  "error-message-key.authentication_required_for_exam_exercise.title": "Sign in required",
  "error-message-key.authentication_required_for_exam_exercise.message":
    "Please sign in to view exam exercises.",
  "error-message-key.course_slug_already_taken.title": "Slug is already in use",
  "error-message-key.course_slug_already_taken.message":
    "Another course is already using this slug. Please choose a different one.",
  "error-message-key.chapter_points_requirement_not_met.title": "Not enough points yet",
  "error-message-key.chapter_points_requirement_not_met.message":
    "You need more points in this chapter before you can mark it as done.",
  "error-issue-code.missing_exercise_type.message": "Missing exercise type for exercise task.",
}

const t = ((key: string, options?: { defaultValue?: string }): string =>
  translations[key] ?? options?.defaultValue ?? "") as unknown as TFunction<"errors">

describe("resolveErrorDisplayCopy", () => {
  test("prefers localized issue-code message over generic message_key message", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "validation_error",
        message_key: "validation_error_with_metadata",
        message: "Non-localized backend message",
        errors: [{ path: "exercise_type", code: "missing_exercise_type", message: "raw" }],
        metadata: { block_id: "block-1" },
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Invalid input")
    expect(resolved.message).toBe("Missing exercise type for exercise task.")
  })

  test("falls back to generic message_key message when issue code translation is missing", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "validation_error",
        message_key: "validation_error_with_metadata",
        message: "Non-localized backend message",
        errors: [{ path: "exercise_type", code: "some_other_issue", message: "raw" }],
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Invalid input")
    expect(resolved.message).toBe("Please check the highlighted content and try again.")
  })

  test("uses localized copy for chapter_not_open_yet message key", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "unauthorized",
        message_key: "chapter_not_open_yet",
        message: "Chapter is not open yet.",
        errors: [],
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Chapter is closed")
    expect(resolved.message).toBe("This chapter is not open yet.")
  })

  test("uses localized copy when marking a chapter as done needs more points", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "forbidden",
        message_key: "chapter_points_requirement_not_met",
        message: "Chapter points requirement not met",
        errors: [],
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Not enough points yet")
    expect(resolved.message).toBe(
      "You need more points in this chapter before you can mark it as done.",
    )
  })

  test("uses localized copy for course_slug_already_taken message key", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "validation_error",
        message_key: "course_slug_already_taken",
        message: "A course with this slug already exists.",
        errors: [],
      },
      t,
    )

    expect(view.category).toBe("validation")

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Slug is already in use")
    expect(resolved.message).toBe(
      "Another course is already using this slug. Please choose a different one.",
    )
  })

  test("uses localized copy for authentication_required_for_exam_exercise message key", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "unauthorized",
        message_key: "authentication_required_for_exam_exercise",
        message: "User must be authenticated to view exam exercises",
        errors: [],
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Sign in required")
    expect(resolved.message).toBe("Please sign in to view exam exercises.")
  })
})
