import type { ParseKeys, TFunction } from "i18next"

import type {
  ChapterLockPreview,
  ChapterProgress,
} from "@/generated/course-material-api/types.generated"
import { formatPercent } from "@/shared-module/components"
import { formatPoints } from "@/utils/completionThresholds"

/** The formatted figures both opening descriptions use, from the gating chapter's standing. */
function openingValues(gating: ChapterProgress, locale: string | undefined) {
  return {
    required: formatPoints(gating.unlock_points_required ?? 0, locale),
    maximum: formatPoints(gating.score_maximum, locale),
    given: formatPoints(gating.score_given, locale),
    number: gating.chapter_number,
  }
}

/**
 * Why a chapter that opens by points is still closed, in full sentences, from the standing of the
 * chapter that holds it back.
 */
export function describeChapterOpening(
  gating: ChapterProgress,
  t: TFunction,
  locale: string | undefined,
): string {
  const { required, maximum, given, number } = openingValues(gating, locale)
  return [
    t("chapter-opens-with-points", { required, maximum, number, count: gating.score_maximum }),
    t("chapter-you-have-points", { given, count: gating.score_given }),
  ].join(" ")
}

/** `describeChapterOpening` in one short sentence pair, for a chapter grid card. */
export function describeChapterOpeningShort(
  gating: ChapterProgress,
  t: TFunction,
  locale: string | undefined,
): string {
  return t("chapter-card-opens-with-points", {
    ...openingValues(gating, locale),
    count: gating.score_maximum,
  })
}

/** The sentence about answers awaiting review in the gating chapter; empty when there are none. */
export function describeGatingPendingReviews(
  gating: Pick<ChapterProgress, "pending_review_count" | "chapter_number">,
  t: TFunction,
  key: ParseKeys,
): string[] {
  return gating.pending_review_count > 0
    ? [t(key, { count: gating.pending_review_count, number: gating.chapter_number })]
    : []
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
