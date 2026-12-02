import type { StyleValidationError } from "@/tmc/cli"

import type { ParsedFeedback } from "./gradingFeedback"

/** Translation keys of the style errors a student gets explained in their own language. */
type StyleErrorMessageKey =
  | "style-operator-spacing"
  | "style-separator-spacing"
  | "style-indentation"
  | "style-line-too-long"

/** By check name: pycodestyle's code, or checkstyle's check without its package and suffix. */
const MESSAGE_KEYS: Record<string, StyleErrorMessageKey> = {
  E225: "style-operator-spacing",
  WhitespaceAround: "style-operator-spacing",
  E231: "style-separator-spacing",
  WhitespaceAfter: "style-separator-spacing",
  E111: "style-indentation",
  Indentation: "style-indentation",
  E501: "style-line-too-long",
  LineLength: "style-line-too-long",
}

/**
 * The name a style checker reports a check by, short: `com.puppycrawl...WhitespaceAroundCheck`
 * becomes `WhitespaceAround`; a code such as `E225` stays as it is.
 */
export function styleCheckName(sourceName: string): string {
  const lastSegment = sourceName.split(".").at(-1) ?? sourceName
  return lastSegment.endsWith("Check") && lastSegment !== "Check"
    ? lastSegment.slice(0, -"Check".length)
    : lastSegment
}

/**
 * The check `error` comes from, by its short name, and the key of a translated explanation of it,
 * or null when only its English message exists.
 */
export function styleErrorExplanation(error: StyleValidationError): {
  checkName: string
  messageKey: StyleErrorMessageKey | null
} {
  const checkName = styleCheckName(error.source_name)
  return { checkName, messageKey: MESSAGE_KEYS[checkName] ?? null }
}

/** The lines style errors cite, per file path as the grading names it. */
export function styleErrorLines(feedback: ParsedFeedback | null): Map<string, ReadonlySet<number>> {
  return new Map(
    Object.entries(feedback?.validations?.validation_errors ?? {}).map(([path, errors]) => [
      path,
      new Set(errors.map((error) => error.line)),
    ]),
  )
}
