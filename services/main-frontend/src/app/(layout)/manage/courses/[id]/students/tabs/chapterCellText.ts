import type { TFunction } from "i18next"

import type { UserChapterRequirementStatus } from "@/generated/api/types.generated"
import type { TeacherChapterLockStatus } from "@/utils/chapterLockingStatus"
import { getTeacherChapterLockLabel } from "@/utils/chapterLockingStatus"
import { formatPoints, missingExercises, missingPoints } from "@/utils/completionThresholds"

/** A student's stored lock status in one chapter. */
export interface ChapterLock {
  status: TeacherChapterLockStatus
  lockedByTeacher: boolean
}

/** An icon a chapter cell puts before a word; the students table's legend explains each. */
export type CellIcon = "met" | "inReview" | "notOpen" | "closed"

/** One line of a chapter cell: a figure, and a mark after it. */
export interface CellLine {
  text: string | null
  mark: { icon: CellIcon | null; text: string } | null
}

/** What a students-table chapter cell shows, and the sentence screen readers get instead. */
export interface ChapterCellText {
  lines: CellLine[]
  srText: string
}

/** One student's numbers in one chapter. */
export interface ChapterCellInput {
  points: number
  attempted: number
  exercisesTotal: number
  requirement: UserChapterRequirementStatus | undefined
  lock: ChapterLock | undefined
  /** The student's points in the chapter that opens this one, when one does. */
  gatingChapter: { number: number; points: number; required: number } | null
  /** Whether an earlier chapter is already marked not open, so this one need not say why. */
  isAfterFirstNotOpen: boolean
}

/**
 * Whether the stored status leaves the chapter not open to the student; without one, whether the
 * course opens chapters by points. Only meaningful with chapter locking on.
 */
export const isNotOpen = (opensByPoints: boolean, lock: ChapterLock | undefined): boolean =>
  lock === undefined ? opensByPoints : lock.status === "not_unlocked_yet"

/** The lines and screen-reader sentence of one students-table chapter cell. */
export function describeChapterCell(
  input: ChapterCellInput,
  opensByPoints: boolean,
  isLockingEnabled: boolean,
  t: TFunction,
  locale: string | undefined,
): ChapterCellText {
  const format = (value: number) => formatPoints(value, locale)
  const { requirement, lock } = input
  const lines: CellLine[] = []
  const sentences: string[] = []
  const add = (line: CellLine, sentence: string) => {
    lines.push(line)
    sentences.push(sentence)
  }

  const closed = isLockingEnabled && lock?.lockedByTeacher === true
  const notOpen = isLockingEnabled && !closed && isNotOpen(opensByPoints, lock)
  const hasProgress = input.points > 0 || input.attempted > 0

  if (!(notOpen || closed) || hasProgress) {
    lines.push(pointsLine(input, t, format))
    sentences.push(...pointsSentences(input, t, format))
    add(
      {
        text: t("students-cell-line-attempted", {
          attempted: input.attempted,
          total: input.exercisesTotal,
        }),
        mark: null,
      },
      t("students-cell-attempted", {
        attempted: input.attempted,
        total: input.exercisesTotal,
        count: input.exercisesTotal,
      }),
    )
    const inReview = requirement?.pending_review_count ?? 0
    if (inReview > 0) {
      add(
        {
          text: null,
          mark: { icon: "inReview", text: t("students-cell-line-in-review", { count: inReview }) },
        },
        t("students-cell-in-review", { count: inReview }),
      )
    }
  }

  if (closed) {
    const text = t("students-cell-closed")
    add({ text: null, mark: { icon: "closed", text } }, text)
  } else if (notOpen) {
    const notOpenText = t("students-cell-not-open")
    lines.push({ text: null, mark: { icon: "notOpen", text: notOpenText } })
    const gating = input.isAfterFirstNotOpen ? null : input.gatingChapter
    const short = gating ? missingPoints(gating.required, gating.points) : 0
    if (gating && short > 0) {
      const values = { missing: format(short), chapter: gating.number, count: short }
      add(
        { text: t("students-cell-line-short", values), mark: null },
        t("students-cell-not-open-short", values),
      )
    } else {
      sentences.push(notOpenText)
    }
  } else if (isLockingEnabled && lock?.status === "completed_and_locked") {
    const label = getTeacherChapterLockLabel(t, lock.status)
    add({ text: label, mark: null }, label)
  }

  return {
    lines,
    srText: sentences.map((sentence) => t("students-cell-sentence", { sentence })).join(" "),
  }
}

const missingAmounts = (input: ChapterCellInput) => {
  const pointsRequired = input.requirement?.completion_points_required ?? null
  const exercisesRequired = input.requirement?.completion_exercises_attempted_required ?? null
  return {
    points: missingPoints(pointsRequired, input.points),
    exercises: missingExercises(exercisesRequired, input.attempted),
  }
}

function pointsLine(
  input: ChapterCellInput,
  t: TFunction,
  format: (value: number) => string,
): CellLine {
  const requirement = input.requirement
  const text = format(input.points)
  if (!requirement?.has_completion_requirement) {
    return { text, mark: null }
  }
  if (requirement.meets_completion_requirement) {
    return { text, mark: { icon: "met", text: t("students-cell-line-met") } }
  }
  const missing = missingAmounts(input)
  return {
    text,
    mark: {
      icon: null,
      text:
        missing.points > 0
          ? t("students-cell-line-more", { missing: format(missing.points) })
          : t("students-cell-line-not-met"),
    },
  }
}

function pointsSentences(
  input: ChapterCellInput,
  t: TFunction,
  format: (value: number) => string,
): string[] {
  const sentences = [
    t("students-cell-points", { points: format(input.points), count: input.points }),
  ]
  const requirement = input.requirement
  if (!requirement?.has_completion_requirement) {
    return sentences
  }
  if (requirement.meets_completion_requirement) {
    return [...sentences, t("students-cell-met")]
  }
  const missing = missingAmounts(input)
  if (missing.points > 0) {
    sentences.push(
      t("students-cell-points-missing", { missing: format(missing.points), count: missing.points }),
    )
  }
  if (missing.exercises > 0) {
    sentences.push(t("students-cell-exercises-missing", { count: missing.exercises }))
  }
  return sentences
}
