import type { SisuCaller, SisuDocumentKind } from "@/generated/api/types.generated"

// The i18next literal-string lint only runs on .tsx, so these presentational literals live here.

export const STATUS_PROBLEM = "problem" as const

export const LIST_COMPACT = "compact" as const

/** `DescriptionList.layout` for facts laid out in one wrapping line. */
export const LIST_ROW = "row" as const

export const DIALOG_WIDE = "wide" as const

/** `EmptyState.layout` for a one-line empty state inside a card. */
export const EMPTY_INLINE = "inline" as const

export const BUTTON_LINK = "link" as const

export const BUTTON_MEDIUM = "medium" as const

/** The status group a collapsed Passed stub stands for. */
export const PASSED_GROUP = "passed" as const

export const SINGLE_SELECTION = "single" as const

/** The kinds of stored Sisu documents the panels link to. */
export const SISU_DOCUMENT = {
  assessmentItem: "assessment_item",
  courseUnit: "course_unit",
  realisation: "course_unit_realisation",
} as const satisfies Record<string, SisuDocumentKind>

/** The Sisu callers, in the order the System tab lists them. */
export const SISU_CALLERS = [
  "background",
  "course_descriptions",
  "chatbot",
] as const satisfies readonly SisuCaller[]
