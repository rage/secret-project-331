import type { ParseKeys, TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import { formatPoints, missingExercises, missingPoints } from "@/utils/completionThresholds"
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
  if (lockAvailability !== CHAPTER_AVAILABILITY.OPEN) {
    return lockAvailability
  }
  const opensAt = chapter.opens_at ?? null
  return opensAt !== null && new Date(opensAt) > now
    ? CHAPTER_AVAILABILITY.NOT_OPEN
    : CHAPTER_AVAILABILITY.OPEN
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
  const points = describePointsMeasure(chapter, availability, requiresExam, t, locale)
  const exercises = describeExercisesMeasure(chapter, availability, requiresExam, t, locale)
  const { pendingReview, access } = describeChapterNotes(chapter, availability, gating, t, locale)
  return {
    stateText: describeRowState(chapter, availability, points, exercises, t),
    points,
    exercises,
    key: describeKey(availability, [points, exercises], requiresExam, t),
    notes: [pendingReview, access].filter((note) => note !== null),
  }
}

/** The chapter's points as a row measure; its yellow zone only shows while the chapter is open. */
export function describePointsMeasure(
  chapter: ChapterProgress,
  availability: ChapterAvailability,
  requiresExam: boolean,
  t: TFunction,
  locale: string | undefined,
): ChapterMeasure {
  const format = (value: number) => formatPoints(value, locale)
  const required = chapter.score_required ?? null
  const percentage = chapter.score_required_percentage ?? null
  const missing = missingPoints(required, chapter.score_given)
  return {
    given: chapter.score_given,
    max: chapter.score_maximum,
    missingUntil: availability === CHAPTER_AVAILABILITY.OPEN && missing > 0 ? required : null,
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
    requirementSentence:
      required !== null && percentage !== null
        ? requirementSentence(
            t,
            requiresExam,
            missing > 0,
            {
              missing: format(missing),
              count: missing,
              percentage: formatPercent(percentage, locale),
            },
            {
              missing: "chapter-row-points-missing",
              missingExam: "chapter-row-points-missing-exam",
            },
          )
        : null,
    missingText:
      missing > 0
        ? t("chapter-row-state-points", { missing: format(missing), count: missing })
        : null,
  }
}

/** The chapter's attempted exercises as a row measure; see `describePointsMeasure`. */
export function describeExercisesMeasure(
  chapter: ChapterProgress,
  availability: ChapterAvailability,
  requiresExam: boolean,
  t: TFunction,
  locale: string | undefined,
): ChapterMeasure {
  const required = chapter.attempted_required ?? null
  const percentage = chapter.attempted_required_percentage ?? null
  const missing = missingExercises(required, chapter.attempted_exercises)
  return {
    given: chapter.attempted_exercises,
    max: chapter.total_exercises,
    missingUntil: availability === CHAPTER_AVAILABILITY.OPEN && missing > 0 ? required : null,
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
    requirementSentence:
      required !== null && percentage !== null
        ? requirementSentence(
            t,
            requiresExam,
            missing > 0,
            { missing, count: missing, percentage: formatPercent(percentage, locale) },
            {
              missing: "chapter-row-exercises-missing",
              missingExam: "chapter-row-exercises-missing-exam",
            },
          )
        : null,
    missingText: missing > 0 ? t("chapter-row-state-exercises", { missing, count: missing }) : null,
  }
}

/** The requirement as one sentence, worded as exam eligibility when `requiresExam`. */
function requirementSentence(
  t: TFunction,
  requiresExam: boolean,
  isMissing: boolean,
  values: { missing: number | string; count: number; percentage: string },
  keys: { missing: ParseKeys; missingExam: ParseKeys },
): string {
  if (isMissing) {
    return t(requiresExam ? keys.missingExam : keys.missing, values)
  }
  return requiresExam
    ? t("chapter-row-requirement-met-exam", { percentage: values.percentage })
    : t("chapter-row-requirement-met", { percentage: values.percentage })
}

/**
 * The icon notes about a chapter: a pending review, and why the student can't answer it. Callers
 * order them; the progress block's rows and the chapter grid's cards share this so they say the same.
 */
export function describeChapterNotes(
  chapter: Pick<ChapterProgress, "pending_review_count" | "opens_at">,
  availability: ChapterAvailability,
  gating: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): { pendingReview: ChapterRowNote | null; access: ChapterRowNote | null } {
  const pendingReview: ChapterRowNote | null =
    chapter.pending_review_count > 0
      ? {
          kind: "pendingReview",
          label: t("chapter-row-icon-pending-reviews", { count: chapter.pending_review_count }),
          text: t("chapter-row-pending-reviews", { count: chapter.pending_review_count }),
        }
      : null
  return { pendingReview, access: describeAccessNote(chapter, availability, gating, t, locale) }
}

function describeAccessNote(
  chapter: Pick<ChapterProgress, "opens_at">,
  availability: ChapterAvailability,
  gating: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): ChapterRowNote | null {
  switch (availability) {
    case CHAPTER_AVAILABILITY.OPEN:
      return null
    case CHAPTER_AVAILABILITY.NOT_OPEN:
      return {
        kind: "notOpen",
        label: t("chapter-status-not-open-yet"),
        text: [t("chapter-row-not-open"), ...describeOpening(chapter, gating, t, locale)].join(" "),
      }
    case CHAPTER_AVAILABILITY.CLOSED:
      return { kind: "closed", label: t("chapter-row-icon-closed"), text: t("chapter-row-closed") }
    case CHAPTER_AVAILABILITY.LOCKED:
      return { kind: "locked", label: t("chapter-row-icon-locked"), text: t("chapter-row-locked") }
  }
}

function describeOpening(
  chapter: Pick<ChapterProgress, "opens_at">,
  gating: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): string[] {
  if (gating) {
    const pending =
      gating.pending_review_count > 0
        ? [
            t("chapter-row-gating-pending-reviews", {
              count: gating.pending_review_count,
              number: gating.chapter_number,
            }),
          ]
        : []
    return [describeChapterOpeningShort(gating, t, locale), ...pending]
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
  if (availability === CHAPTER_AVAILABILITY.CLOSED) {
    return t("chapter-row-icon-closed")
  }
  if (availability === CHAPTER_AVAILABILITY.LOCKED) {
    return t("chapter-row-icon-locked")
  }
  if (availability === CHAPTER_AVAILABILITY.NOT_OPEN) {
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
  if (availability !== CHAPTER_AVAILABILITY.OPEN) {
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
