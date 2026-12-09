import type { TFunction } from "i18next"

import { normalizeErrorForDisplay } from "../normalizeErrorForDisplay"
import { resolveErrorDisplayCopy } from "../resolveErrorDisplayCopy"

const translations: Record<string, string> = {
  "error-message-key.validation_error_with_cms_anchor_block_id.title": "Invalid input",
  "error-message-key.validation_error_with_cms_anchor_block_id.message":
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
        message_key: { validation_error_with_cms_anchor_block_id: { block_id: "block-1" } },
        message: "Non-localized backend message",
        errors: [{ path: "exercise_type", code: "missing_exercise_type", message: "raw" }],
      },
      t,
    )

    const resolved = resolveErrorDisplayCopy(view, t)

    expect(resolved.title).toBe("Invalid input")
    expect(resolved.message).toBe("Missing exercise type for exercise task.")
    expect(view.blockId).toBe("block-1")
  })

  test("falls back to generic message_key message when issue code translation is missing", () => {
    const view = normalizeErrorForDisplay(
      {
        type: "validation_error",
        message_key: { validation_error_with_cms_anchor_block_id: { block_id: "block-1" } },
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

  describe("chapter unlock refusals", () => {
    const refusalTranslations: Record<string, string> = {
      "error-message-key.chapters_open_by_points_with_teacher_reviewed_exercises.title":
        "Chapters can't open by points",
      "error-message-key.chapters_open_by_points_with_teacher_reviewed_exercises.message":
        "Change these exercises first: {{exercises}}.",
      "error-message-key.modules_without_chapter_unlock_points_percentage.title":
        "Points needed to open chapters are missing",
      "error-message-key.modules_without_chapter_unlock_points_percentage.message":
        "Set it for these modules: {{modules}}.",
      "error-metadata.exercise-in-chapter":
        '"{{name}}" in chapter {{chapterNumber}} ({{chapterName}})',
      "error-metadata.named-module": '"{{name}}"',
      "error-metadata.default-module": "the default module",
    }
    const interpolatingT = ((
      key: string,
      options?: Record<string, unknown> & { replace?: Record<string, unknown> },
    ): string =>
      (refusalTranslations[key] ?? "").replaceAll(/\{\{(\w+)\}\}/g, (_, name: string) =>
        String((options?.replace ?? options)?.[name]),
      )) as unknown as TFunction<"errors">

    test("lists the exercises to change", () => {
      const view = normalizeErrorForDisplay(
        {
          type: "validation_error",
          message_key: {
            chapters_open_by_points_with_teacher_reviewed_exercises: {
              exercises: [
                {
                  exercise_id: "e1",
                  exercise_name: "Teacher Reviewed Exercise",
                  chapter_number: 2,
                  chapter_name: "Loops",
                },
                {
                  exercise_id: "e2",
                  exercise_name: "Essay",
                  chapter_number: 3,
                  chapter_name: "IO",
                },
              ],
            },
          },
          message: "English server message",
        },
        interpolatingT,
      )

      const resolved = resolveErrorDisplayCopy(view, interpolatingT)

      expect(view.category).toBe("validation")
      expect(resolved.title).toBe("Chapters can't open by points")
      expect(resolved.message).toBe(
        'Change these exercises first: "Teacher Reviewed Exercise" in chapter 2 (Loops), "Essay" in chapter 3 (IO).',
      )
    })

    test("names the default module when it has no name", () => {
      const view = normalizeErrorForDisplay(
        {
          type: "validation_error",
          message_key: {
            modules_without_chapter_unlock_points_percentage: { module_names: [null, "Advanced"] },
          },
          message: "English server message",
        },
        interpolatingT,
      )

      const resolved = resolveErrorDisplayCopy(view, interpolatingT)

      expect(resolved.message).toBe('Set it for these modules: the default module, "Advanced".')
    })
  })
})
