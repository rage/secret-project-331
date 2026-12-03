import type { TFunction } from "i18next"

import type {
  ChapterLockPreview,
  ChapterProgress,
} from "@/generated/course-material-api/types.generated"
import { formatPoints, roundPoints } from "@/utils/completionThresholds"
import { formatPercent } from "@/utils/percent"

/**
 * Why a chapter that opens by points is still closed, in full sentences, from the standing of the
 * chapter that holds it back.
 */
export function describeChapterOpening(
  gating: ChapterProgress,
  t: TFunction,
  locale: string | undefined,
): string {
  const required = gating.unlock_points_required ?? 0
  const format = (value: number) => formatPoints(value, locale)
  return [
    t("chapter-opens-with-points", {
      required: format(required),
      maximum: format(gating.score_maximum),
      number: gating.chapter_number,
      count: gating.score_maximum,
    }),
    t("chapter-you-have-points", {
      given: format(gating.score_given),
      count: gating.score_given,
    }),
  ].join(" ")
}

/** `describeChapterOpening` in one short sentence pair, for a chapter grid card. */
export function describeChapterOpeningShort(
  gating: ChapterProgress,
  t: TFunction,
  locale: string | undefined,
): string {
  const required = gating.unlock_points_required ?? 0
  return t("chapter-card-opens-with-points", {
    required: formatPoints(required, locale),
    maximum: formatPoints(gating.score_maximum, locale),
    number: gating.chapter_number,
    given: formatPoints(gating.score_given, locale),
    count: gating.score_maximum,
  })
}

/**
 * What this chapter's points mean for the chapter it opens: how many more are needed, or that
 * there are enough. `null` when the chapter opens nothing by points. `opened` is `null` when the
 * opened chapter has no exercises, which leaves its number unknown.
 */
export function describeUnlockHint(
  chapter: ChapterProgress,
  opened: ChapterProgress | null,
  t: TFunction,
  locale: string | undefined,
): string | null {
  const required = chapter.unlock_points_required ?? null
  if (required === null) {
    return null
  }
  if (chapter.meets_unlock_requirement) {
    return opened
      ? t("chapter-unlock-hint-met", { number: opened.chapter_number })
      : t("chapter-unlock-hint-met-next")
  }
  const missing = Math.max(roundPoints(required - chapter.score_given), 0)
  const values = { missing: formatPoints(missing, locale), count: missing }
  return opened
    ? t("chapter-unlock-hint-points-needed", { ...values, number: opened.chapter_number })
    : t("chapter-unlock-hint-points-needed-next", values)
}

/**
 * What marking a chapter as done asks for, from the lock preview; `null` without a requirement.
 * `isMet` decides whether the lock button can be used.
 */
export function describeLockRequirement(
  preview: Pick<
    ChapterLockPreview,
    "points_given" | "points_required" | "points_required_percentage" | "meets_points_requirement"
  >,
  t: TFunction,
  locale: string | undefined,
): { isMet: boolean; text: string } | null {
  const required = preview.points_required ?? null
  if (required === null) {
    return null
  }
  if (preview.meets_points_requirement) {
    return { isMet: true, text: t("lock-chapter-points-requirement-met") }
  }
  return {
    isMet: false,
    text: t("lock-chapter-points-requirement", {
      percentage: formatPercent(preview.points_required_percentage ?? 0, locale),
      required: formatPoints(required, locale),
      given: formatPoints(preview.points_given, locale),
      count: required,
    }),
  }
}
