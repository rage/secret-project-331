import type {
  AdminLikelyIgnoringBatchConfirmedRow,
  AdminLikelyIgnoringBatchGroup,
  AdminLikelyIgnoringBatchRow,
  AdminLikelyIgnoringBatchRowAtLevel,
  AdminLikelyIgnoringBatchRunResult,
  MatchConfidence,
} from "@/generated/api/types.generated"

/** The groups of the preview in the order they are listed. */
export const BATCH_GROUPS = [
  "matched",
  "not_enrolled",
  "several_possible",
  "hand_check",
] as const satisfies readonly AdminLikelyIgnoringBatchGroup[]

/** The levels, strongest first. */
export const MATCH_LEVELS = [
  "same_address",
  "same_name_and_email_username",
  "same_full_name",
] as const satisfies readonly MatchConfidence[]

export const DEFAULT_MATCH_LEVEL: MatchConfidence = "same_name_and_email_username"

/** Rows shown per group before "Show more". */
export const GROUP_PREVIEW_ROWS = 5

/** A preview row as the batch would treat it at one choice. */
export type BatchRow = Omit<AdminLikelyIgnoringBatchRow, "at_levels"> &
  Omit<AdminLikelyIgnoringBatchRowAtLevel, "min_confidence">

/**
 * The rows as the run would group them at `choice`. The server computes each level with rows nobody
 * resembles marked not enrolled; with that off, the run leaves them for a hand check instead.
 */
export const rowsAt = (
  rows: readonly AdminLikelyIgnoringBatchRow[],
  level: MatchConfidence,
  isMarkingNotEnrolled: boolean,
): BatchRow[] =>
  rows.flatMap(({ at_levels, ...row }) => {
    const atLevel = at_levels.find((entry) => entry.min_confidence === level)
    if (!atLevel) {
      return []
    }
    const { min_confidence: _level, ...outcome } = atLevel
    if (outcome.group === "not_enrolled" && !isMarkingNotEnrolled) {
      return [{ ...row, ...outcome, group: "hand_check", hand_check_reason: "nobody_similar" }]
    }
    return [{ ...row, ...outcome }]
  })

export type GroupedRows = Record<AdminLikelyIgnoringBatchGroup, BatchRow[]>

export const groupRows = (rows: readonly BatchRow[]): GroupedRows => {
  const grouped: GroupedRows = {
    matched: [],
    not_enrolled: [],
    several_possible: [],
    hand_check: [],
  }
  for (const row of rows) {
    grouped[row.group].push(row)
  }
  return grouped
}

/** Course codes the rows are on; a row without a code counts by its course name. */
export const distinctCourseCount = (
  rows: readonly Pick<AdminLikelyIgnoringBatchRow, "course_code" | "course_name">[],
): number => new Set(rows.map((row) => row.course_code ?? row.course_name)).size

export interface RunPlan {
  /** The rows the run is asked to act on: matched ones, and not-enrolled ones when marked. */
  rows: AdminLikelyIgnoringBatchConfirmedRow[]
  /** Each gets the link; those not counted in `earlierEmailsCount` get the first-contact text. */
  matchedCount: number
  /** Each gets one email. */
  notEnrolledCount: number
  earlierEmailsCount: number
  noticeEmailCount: number
  totalEmailCount: number
}

export const planRun = (grouped: GroupedRows, isMarkingNotEnrolled: boolean): RunPlan => {
  const matched = grouped.matched
  const notEnrolled = isMarkingNotEnrolled ? grouped.not_enrolled : []
  const earlierEmailsCount = matched.filter((row) => row.earlier_linking_email_count > 0).length
  const noticeEmailCount = matched.reduce((sum, row) => sum + row.notice_recipient_count, 0)
  return {
    rows: [...matched, ...notEnrolled].map((row) => ({
      credit_registration_id: row.credit_registration_id,
      group: row.group,
    })),
    matchedCount: matched.length,
    notEnrolledCount: notEnrolled.length,
    earlierEmailsCount,
    noticeEmailCount,
    totalEmailCount: matched.length + noticeEmailCount + notEnrolled.length,
  }
}

export interface RunTotals {
  matchedCount: number
  notEnrolledCount: number
  skippedCount: number
  failedCount: number
}

export const runTotals = (result: AdminLikelyIgnoringBatchRunResult): RunTotals => {
  const countOf = (outcome: AdminLikelyIgnoringBatchRunResult["rows"][number]["outcome"]) =>
    result.rows.filter((row) => row.outcome === outcome).length
  return {
    matchedCount: countOf("marked_likely_ignoring"),
    notEnrolledCount: countOf("marked_not_enrolled"),
    skippedCount: countOf("no_longer_qualifies") + countOf("refused"),
    failedCount: countOf("failed"),
  }
}

export interface LevelCount {
  matchedCount: number
  severalPossibleCount: number
}

export const levelCounts = (
  rows: readonly AdminLikelyIgnoringBatchRow[],
): Record<MatchConfidence, LevelCount> => {
  const countAt = (level: MatchConfidence): LevelCount => {
    const grouped = groupRows(rowsAt(rows, level, false))
    return {
      matchedCount: grouped.matched.length,
      severalPossibleCount: grouped.several_possible.length,
    }
  }
  return {
    same_address: countAt("same_address"),
    same_name_and_email_username: countAt("same_name_and_email_username"),
    same_full_name: countAt("same_full_name"),
  }
}

/** Rows nobody on the enrollment list resembles; the same at every level. */
export const notEnrolledCount = (rows: readonly AdminLikelyIgnoringBatchRow[]): number =>
  groupRows(rowsAt(rows, DEFAULT_MATCH_LEVEL, true)).not_enrolled.length

/** Column ids of the preview and level tables. */
export const BATCH_COLUMN = {
  account: "account",
  sisuPerson: "sisu-person",
  course: "course",
  level: "level",
  evidence: "evidence",
  matched: "matched",
  several: "several",
  result: "result",
  students: "students",
  emails: "emails",
} as const

/** Row keys of the confirm step's table. */
export const RESULT_ROW = {
  matched: "matched",
  notEnrolled: "not-enrolled",
  several: "several",
  handCheck: "hand-check",
} as const
