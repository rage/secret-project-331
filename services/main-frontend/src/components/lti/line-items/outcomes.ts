import type { TFunction } from "i18next"

/** The outcomes that the backend logs: `ToolScoreOutcome::as_str` and `unreadable`. */
const OUTCOME_KEYS = {
  cleared: "line-item-outcome-cleared",
  deadline_passed: "line-item-outcome-deadline-passed",
  dropped_by_reset: "line-item-outcome-dropped-by-reset",
  invalid_score: "line-item-outcome-invalid-score",
  invalid_timestamp: "line-item-outcome-invalid-timestamp",
  locked: "line-item-outcome-locked",
  not_found: "line-item-outcome-not-found",
  not_final: "line-item-outcome-not-final",
  not_in_course: "line-item-outcome-not-in-course",
  not_launched: "line-item-outcome-not-launched",
  not_newer: "line-item-outcome-not-newer",
  not_open: "line-item-outcome-not-open",
  overridden_by_teacher: "line-item-outcome-overridden-by-teacher",
  tool_not_available: "line-item-outcome-tool-not-available",
  unknown_learner: "line-item-outcome-unknown-learner",
  unreadable: "line-item-outcome-unreadable",
} as const

const isKnown = (outcome: string): outcome is keyof typeof OUTCOME_KEYS =>
  Object.hasOwn(OUTCOME_KEYS, outcome)

/** What happened to the score. An outcome added later shows its code until it has a text here. */
export const outcomeText = (t: TFunction<"lti">, outcome: string): string =>
  isKnown(outcome) ? t(OUTCOME_KEYS[outcome]) : t("line-item-outcome-other", { code: outcome })
