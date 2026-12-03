import type { TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import { formatPoints, meetsThreshold, roundPoints } from "@/utils/completionThresholds"
import { formatPercent } from "@/utils/percent"

import { describeChapterOpeningShort } from "./chapterOpeningText"

/**
 * Whether the student can work in a chapter; every value but `open` grays out its bars. `closed`
 * is the teacher's doing, `locked` the student's own.
 */
export type ChapterAvailability = "open" | "notOpen" | "closed" | "locked"

/** Named `ChapterAvailability` values, for JSX where literal strings are linted. */
export const CHAPTER_AVAILABILITY = {
  OPEN: "open",
  NOT_OPEN: "notOpen",
  CLOSED: "closed",
  LOCKED: "locked",
} as const satisfies Record<string, ChapterAvailability>

/** A chapter's availability: what its lock status says, and not open before its opening time. */
export function chapterAvailability(
  chapter: Pick<ChapterProgress, "opens_at">,
  lockAvailability: ChapterAvailability,
  now: Date,
): ChapterAvailability {
  if (lockAvailability !== "open") {
    return lockAvailability
  }
  const opensAt = chapter.opens_at ?? null
  return opensAt !== null && new Date(opensAt) > now ? "notOpen" : "open"
}

/** A bar color that a chapter row's key explains. */
export type ChapterBarPart = "given" | "missing" | "rest" | "grayGiven" | "grayRest"

/** One measure of a chapter row: its bar and the words that say the same. */
export interface ChapterMeasure {
  given: number
  max: number
  /** End of the yellow zone; `null` when the row shows none. */
  missingUntil: number | null
  /** The visible count, which screen readers skip for `srText`. */
  givenText: string
  maxText: string
  /** "Points: 7.5 of 12." */
  srText: string
  /** "7.5 of 12 points." */
  countSentence: string
  /** What the completion requirement asks of this measure; `null` without one. */
  requirementSentence: string | null
  /** "0.9 more points"; `null` when nothing is missing. */
  missingText: string | null
}

/** Something about a chapter that its name carries an icon for. */
export interface ChapterRowNote {
  kind: "pendingReview" | "notOpen" | "closed" | "locked"
  /** The icon button's name. */
  label: string
  /** The full explanation in the row's toggletip. */
  text: string
}

/** Everything a per-chapter course progress row says, so its text and bars cannot disagree. */
export interface ChapterRowText {
  /** Read after the chapter name: "0.9 more points", "Not open yet". */
  stateText: string
  points: ChapterMeasure
  exercises: ChapterMeasure
  /** Only the colors the row shows. */
  key: { part: ChapterBarPart; text: string }[]
  notes: ChapterRowNote[]
}

/**
 * Describes one chapter's row in a per-chapter module's progress. `gating` is the chapter whose
 * points open this one, if any; `requiresExam` words the requirement as exam eligibility.
 */
export function describeChapterRow(
  chapter: ChapterProgress,
  availability: ChapterAvailability,
  gating: ChapterProgress | null,
  requiresExam: boolean,
  t: TFunction,
  locale: string | undefined,
): ChapterRowText {
  const isOpen = availability === "open"
  const format = (value: number) => formatPoints(value, locale)

  const pointsRequired = chapter.score_required ?? null
  const pointsPercentage = chapter.score_required_percentage ?? null
  const pointsMissing =
    pointsRequired === null || meetsThreshold(pointsRequired, chapter.score_given)
      ? 0
      : roundPoints(pointsRequired - chapter.score_given)
  const pointsMissingText =
    pointsMissing > 0
      ? t("chapter-row-state-points", { missing: format(pointsMissing), count: pointsMissing })
      : null
  let pointsRequirementSentence: string | null = null
  if (pointsRequired !== null && pointsPercentage !== null) {
    const percentage = formatPercent(pointsPercentage, locale)
    const values = { missing: format(pointsMissing), count: pointsMissing, percentage }
    if (pointsMissing > 0) {
      pointsRequirementSentence = requiresExam
        ? t("chapter-row-points-missing-exam", values)
        : t("chapter-row-points-missing", values)
    } else {
      pointsRequirementSentence = requiresExam
        ? t("chapter-row-requirement-met-exam", { percentage })
        : t("chapter-row-requirement-met", { percentage })
    }
  }
  const points: ChapterMeasure = {
    given: chapter.score_given,
    max: chapter.score_maximum,
    missingUntil: isOpen && pointsMissing > 0 ? pointsRequired : null,
    givenText: format(chapter.score_given),
    maxText: format(chapter.score_maximum),
    srText: t("chapter-row-points-sr", {
      given: format(chapter.score_given),
      max: format(chapter.score_maximum),
    }),
    countSentence: t("chapter-row-points-count", {
      given: format(chapter.score_given),
      max: format(chapter.score_maximum),
      count: chapter.score_maximum,
    }),
    requirementSentence: pointsRequirementSentence,
    missingText: pointsMissingText,
  }

  const attemptedRequired = chapter.attempted_required ?? null
  const attemptedPercentage = chapter.attempted_required_percentage ?? null
  const attemptedMissing =
    attemptedRequired === null ? 0 : Math.max(attemptedRequired - chapter.attempted_exercises, 0)
  let exercisesRequirementSentence: string | null = null
  if (attemptedRequired !== null && attemptedPercentage !== null) {
    const percentage = formatPercent(attemptedPercentage, locale)
    const values = { missing: attemptedMissing, count: attemptedMissing, percentage }
    if (attemptedMissing > 0) {
      exercisesRequirementSentence = requiresExam
        ? t("chapter-row-exercises-missing-exam", values)
        : t("chapter-row-exercises-missing", values)
    } else {
      exercisesRequirementSentence = requiresExam
        ? t("chapter-row-requirement-met-exam", { percentage })
        : t("chapter-row-requirement-met", { percentage })
    }
  }
  const exercises: ChapterMeasure = {
    given: chapter.attempted_exercises,
    max: chapter.total_exercises,
    missingUntil: isOpen && attemptedMissing > 0 ? attemptedRequired : null,
    givenText: String(chapter.attempted_exercises),
    maxText: String(chapter.total_exercises),
    srText: t("chapter-row-exercises-sr", {
      given: chapter.attempted_exercises,
      max: chapter.total_exercises,
    }),
    countSentence: t("chapter-row-exercises-count", {
      given: chapter.attempted_exercises,
      max: chapter.total_exercises,
      count: chapter.total_exercises,
    }),
    requirementSentence: exercisesRequirementSentence,
    missingText:
      attemptedMissing > 0
        ? t("chapter-row-state-exercises", { missing: attemptedMissing, count: attemptedMissing })
        : null,
  }

  return {
    stateText: describeRowState(chapter, availability, points, exercises, t),
    points,
    exercises,
    key: describeKey(availability, [points, exercises], requiresExam, t),
    notes: describeChapterNotes(chapter, availability, gating, t, locale),
  }
}

/**
 * The icon notes about a chapter: a pending review first, then why the student can't answer it.
 * Shared by the progress block's rows and the chapter grid's cards so the two say the same.
 */
export function describeChapterNotes(
  chapter: Pick<ChapterProgress, "pending_review_count" | "opens_at">,
  availability: ChapterAvailability,
  gating: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): ChapterRowNote[] {
  const notes: ChapterRowNote[] = []
  if (chapter.pending_review_count > 0) {
    notes.push({
      kind: "pendingReview",
      label: t("chapter-row-icon-pending-reviews", { count: chapter.pending_review_count }),
      text: t("chapter-row-pending-reviews", { count: chapter.pending_review_count }),
    })
  }
  if (availability === "notOpen") {
    notes.push({
      kind: "notOpen",
      label: t("chapter-status-not-open-yet"),
      text: [t("chapter-row-not-open"), ...describeOpening(chapter, gating, t, locale)].join(" "),
    })
  }
  if (availability === "closed") {
    notes.push({
      kind: "closed",
      label: t("chapter-row-icon-closed"),
      text: t("chapter-row-closed"),
    })
  }
  if (availability === "locked") {
    notes.push({
      kind: "locked",
      label: t("chapter-row-icon-locked"),
      text: t("chapter-row-locked"),
    })
  }
  return notes
}

function describeOpening(
  chapter: Pick<ChapterProgress, "opens_at">,
  gating: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): string[] {
  if (gating) {
    return [describeChapterOpeningShort(gating, t, locale)]
  }
  const opensAt = chapter.opens_at ?? null
  if (opensAt === null) {
    return []
  }
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "long", timeStyle: "short" }).format(
    new Date(opensAt),
  )
  return [t("chapter-row-opens-on", { date })]
}

function describeRowState(
  chapter: ChapterProgress,
  availability: ChapterAvailability,
  points: ChapterMeasure,
  exercises: ChapterMeasure,
  t: TFunction,
): string {
  if (availability === "closed") {
    return t("chapter-row-icon-closed")
  }
  if (availability === "locked") {
    return t("chapter-row-icon-locked")
  }
  if (availability === "notOpen") {
    return t("chapter-status-not-open-yet")
  }
  if (chapter.meets_requirement) {
    return t("chapter-requirement-met")
  }
  if (points.missingText !== null && exercises.missingText !== null) {
    return t("chapter-row-state-both", {
      points: points.missingText,
      exercises: exercises.missingText,
    })
  }
  return points.missingText ?? exercises.missingText ?? t("chapter-completion-requirement-not-met")
}

function describeKey(
  availability: ChapterAvailability,
  measures: ChapterMeasure[],
  requiresExam: boolean,
  t: TFunction,
): ChapterRowText["key"] {
  const hasGiven = measures.some((measure) => measure.given > 0)
  if (availability !== "open") {
    return [
      ...(hasGiven ? [{ part: "grayGiven" as const, text: t("chapter-row-key-given") }] : []),
      {
        part: "grayRest",
        text: {
          closed: t("chapter-row-key-closed"),
          locked: t("chapter-row-key-locked"),
          notOpen: t("chapter-row-key-not-open"),
        }[availability],
      },
    ]
  }
  const key: ChapterRowText["key"] = []
  if (hasGiven) {
    key.push({ part: "given", text: t("chapter-row-key-given") })
  }
  if (measures.some((measure) => measure.missingUntil !== null)) {
    key.push({
      part: "missing",
      text: requiresExam ? t("chapter-row-key-missing-exam") : t("chapter-row-key-missing"),
    })
  }
  if (
    measures.some((measure) => Math.max(measure.given, measure.missingUntil ?? 0) < measure.max)
  ) {
    key.push({ part: "rest", text: t("chapter-row-key-rest") })
  }
  return key
}
