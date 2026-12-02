import type { TFunction } from "i18next"

import { formatPercent } from "@/components/credit-registration/admin/percent"
import type {
  ChapterLockPreview,
  ChapterProgress,
} from "@/generated/course-material-api/types.generated"
import { formatPoints } from "@/utils/completionThresholds"

import { hasEnoughPoints } from "./progressText"

/** The points to two decimals, without float noise. */
const roundPoints = (points: number) => Math.round(points * 100) / 100

/** The requirement as a percentage of the chapter's points; the API sends only the points. */
const percentageOfMaximum = (required: number, maximum: number) =>
  maximum > 0 ? Math.round((required / maximum) * 100) : 0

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
    t("chapter-opens-with-points-percentage", {
      percentage: formatPercent(percentageOfMaximum(required, gating.score_maximum), locale),
      number: gating.chapter_number,
    }),
    t("chapter-opens-with-points-amount", {
      required: format(required),
      maximum: format(gating.score_maximum),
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
    number: gating.chapter_number,
    given: formatPoints(gating.score_given, locale),
    count: required,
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
  preview: Pick<ChapterLockPreview, "points_given" | "points_maximum" | "points_required">,
  t: TFunction,
  locale: string | undefined,
): { isMet: boolean; text: string } | null {
  const required = preview.points_required ?? null
  if (required === null) {
    return null
  }
  if (hasEnoughPoints(preview.points_given, required)) {
    return { isMet: true, text: t("lock-chapter-points-requirement-met") }
  }
  return {
    isMet: false,
    text: t("lock-chapter-points-requirement", {
      percentage: formatPercent(percentageOfMaximum(required, preview.points_maximum), locale),
      required: formatPoints(required, locale),
      given: formatPoints(preview.points_given, locale),
      count: required,
    }),
  }
}
