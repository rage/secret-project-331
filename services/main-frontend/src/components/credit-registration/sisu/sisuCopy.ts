import { parseDate } from "@internationalized/date"

import type {
  AffectedStudents,
  DegreeMethodSelection,
  SisuCatalogCheck,
  SisuCatalogCheckOutcome,
  SisuRowCause,
  SisuSubjectKind,
  SisuValidityPeriod,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"
import { translateKey, widenedLookup } from "../labelFrom"

/** Name and one-line meaning per check. Typed exhaustively so a new backend check fails tsc. */
const SISU_CHECK_KEYS = {
  open_university_method_not_automatic: {
    name: "credit-registration-sisu-check-open-university-method-not-automatic-name",
    meaning: "credit-registration-sisu-check-open-university-method-not-automatic-meaning",
  },
  degree_method_not_automatic: {
    name: "credit-registration-sisu-check-degree-method-not-automatic-name",
    meaning: "credit-registration-sisu-check-degree-method-not-automatic-meaning",
  },
  no_responsible_teacher: {
    name: "credit-registration-sisu-check-no-responsible-teacher-name",
    meaning: "credit-registration-sisu-check-no-responsible-teacher-meaning",
  },
  course_unit_not_active: {
    name: "credit-registration-sisu-check-course-unit-not-active-name",
    meaning: "credit-registration-sisu-check-course-unit-not-active-meaning",
  },
  assessment_item_not_active: {
    name: "credit-registration-sisu-check-assessment-item-not-active-name",
    meaning: "credit-registration-sisu-check-assessment-item-not-active-meaning",
  },
  no_live_realisation: {
    name: "credit-registration-sisu-check-no-live-realisation-name",
    meaning: "credit-registration-sisu-check-no-live-realisation-meaning",
  },
  tracked_realisation_ended: {
    name: "credit-registration-sisu-check-tracked-realisation-ended-name",
    meaning: "credit-registration-sisu-check-tracked-realisation-ended-meaning",
  },
  product_on_other_version: {
    name: "credit-registration-sisu-check-product-on-other-version-name",
    meaning: "credit-registration-sisu-check-product-on-other-version-meaning",
  },
  module_grade_scale_mismatch: {
    name: "credit-registration-sisu-check-module-grade-scale-mismatch-name",
    meaning: "credit-registration-sisu-check-module-grade-scale-mismatch-meaning",
  },
  method_credits_mismatch: {
    name: "credit-registration-sisu-check-method-credits-mismatch-name",
    meaning: "credit-registration-sisu-check-method-credits-mismatch-meaning",
  },
  open_university_method_without_product: {
    name: "credit-registration-sisu-check-open-university-method-without-product-name",
    meaning: "credit-registration-sisu-check-open-university-method-without-product-meaning",
  },
  product_excludes_live_realisation: {
    name: "credit-registration-sisu-check-product-excludes-live-realisation-name",
    meaning: "credit-registration-sisu-check-product-excludes-live-realisation-meaning",
  },
  product_validity_ends_soon: {
    name: "credit-registration-sisu-check-product-validity-ends-soon-name",
    meaning: "credit-registration-sisu-check-product-validity-ends-soon-meaning",
  },
  course_unit_not_approved: {
    name: "credit-registration-sisu-check-course-unit-not-approved-name",
    meaning: "credit-registration-sisu-check-course-unit-not-approved-meaning",
  },
  borrowed_assessment_item: {
    name: "credit-registration-sisu-check-borrowed-assessment-item-name",
    meaning: "credit-registration-sisu-check-borrowed-assessment-item-meaning",
  },
  grade_scale_differs: {
    name: "credit-registration-sisu-check-grade-scale-differs-name",
    meaning: "credit-registration-sisu-check-grade-scale-differs-meaning",
  },
  study_field_count: {
    name: "credit-registration-sisu-check-study-field-count-name",
    meaning: "credit-registration-sisu-check-study-field-count-meaning",
  },
  no_responsible_organisation: {
    name: "credit-registration-sisu-check-no-responsible-organisation-name",
    meaning: "credit-registration-sisu-check-no-responsible-organisation-meaning",
  },
  assessment_item_in_several_versions: {
    name: "credit-registration-sisu-check-assessment-item-in-several-versions-name",
    meaning: "credit-registration-sisu-check-assessment-item-in-several-versions-meaning",
  },
  live_versions_differ: {
    name: "credit-registration-sisu-check-live-versions-differ-name",
    meaning: "credit-registration-sisu-check-live-versions-differ-meaning",
  },
  realisation_on_old_version: {
    name: "credit-registration-sisu-check-realisation-on-old-version-name",
    meaning: "credit-registration-sisu-check-realisation-on-old-version-meaning",
  },
  several_course_unit_groups: {
    name: "credit-registration-sisu-check-several-course-unit-groups-name",
    meaning: "credit-registration-sisu-check-several-course-unit-groups-meaning",
  },
  realisation_coverage_gap: {
    name: "credit-registration-sisu-check-realisation-coverage-gap-name",
    meaning: "credit-registration-sisu-check-realisation-coverage-gap-meaning",
  },
  no_continuous_enrolment: {
    name: "credit-registration-sisu-check-no-continuous-enrolment-name",
    meaning: "credit-registration-sisu-check-no-continuous-enrolment-meaning",
  },
  enrolment_ends_early: {
    name: "credit-registration-sisu-check-enrolment-ends-early-name",
    meaning: "credit-registration-sisu-check-enrolment-ends-early-meaning",
  },
  realisation_without_teacher: {
    name: "credit-registration-sisu-check-realisation-without-teacher-name",
    meaning: "credit-registration-sisu-check-realisation-without-teacher-meaning",
  },
  realisation_shared: {
    name: "credit-registration-sisu-check-realisation-shared-name",
    meaning: "credit-registration-sisu-check-realisation-shared-meaning",
  },
  course_unit_in_cooperation_network: {
    name: "credit-registration-sisu-check-course-unit-in-cooperation-network-name",
    meaning: "credit-registration-sisu-check-course-unit-in-cooperation-network-meaning",
  },
  realisation_in_cooperation_network: {
    name: "credit-registration-sisu-check-realisation-in-cooperation-network-name",
    meaning: "credit-registration-sisu-check-realisation-in-cooperation-network-meaning",
  },
  study_group_required: {
    name: "credit-registration-sisu-check-study-group-required-name",
    meaning: "credit-registration-sisu-check-study-group-required-meaning",
  },
  unexpected_realisation: {
    name: "credit-registration-sisu-check-unexpected-realisation-name",
    meaning: "credit-registration-sisu-check-unexpected-realisation-meaning",
  },
  module_credits_outside_assessment_item: {
    name: "credit-registration-sisu-check-module-credits-outside-assessment-item-name",
    meaning: "credit-registration-sisu-check-module-credits-outside-assessment-item-meaning",
  },
  attainment_language_not_allowed: {
    name: "credit-registration-sisu-check-attainment-language-not-allowed-name",
    meaning: "credit-registration-sisu-check-attainment-language-not-allowed-meaning",
  },
  assessment_item_used_by_other_course_unit: {
    name: "credit-registration-sisu-check-assessment-item-used-by-other-course-unit-name",
    meaning: "credit-registration-sisu-check-assessment-item-used-by-other-course-unit-meaning",
  },
  method_needs_other_assessment_items: {
    name: "credit-registration-sisu-check-method-needs-other-assessment-items-name",
    meaning: "credit-registration-sisu-check-method-needs-other-assessment-items-meaning",
  },
} as const satisfies Record<SisuCatalogCheck, { name: string; meaning: string }>

/** The check's name; the raw id for a check newer than this build. */
export const sisuCheckName = (t: CreditRegistrationTFunction, checkId: string): string => {
  const keys = widenedLookup(SISU_CHECK_KEYS, checkId)
  return keys ? translateKey(t, keys.name) : checkId
}

/** What the check looks for, in one sentence. Empty for a check newer than this build. */
export const sisuCheckMeaning = (t: CreditRegistrationTFunction, checkId: string): string => {
  const keys = widenedLookup(SISU_CHECK_KEYS, checkId)
  return keys ? translateKey(t, keys.meaning) : ""
}

const AFFECTS_KEYS = {
  all: "credit-registration-sisu-affects-all",
  degree: "credit-registration-sisu-affects-degree",
  open_university: "credit-registration-sisu-affects-open-university",
} as const satisfies Record<AffectedStudents, string>

/** Which students a check's findings hold up, e.g. "Open university students". */
export const sisuAffectsLabel = (t: CreditRegistrationTFunction, affects: AffectedStudents) =>
  translateKey(t, widenedLookup(AFFECTS_KEYS, affects) ?? AFFECTS_KEYS.all)

/** Kori gives the end date exclusive; people read a range with its last valid day. */
const lastValidDay = (exclusiveEnd: string): string =>
  parseDate(exclusiveEnd).subtract({ days: 1 }).toString()

/** A validity period as "From 2025-08-01" or "2022-08-01 to 2025-07-31". */
export const sisuValidityLabel = (
  t: CreditRegistrationTFunction,
  validity: SisuValidityPeriod | null | undefined,
): string => {
  const start = validity?.start_date
  const end = validity?.end_date ? lastValidDay(validity.end_date) : null
  if (start && end) {
    return t("credit-registration-sisu-valid-range", { start, end })
  }
  if (start) {
    return t("credit-registration-sisu-valid-from", { start })
  }
  if (end) {
    return t("credit-registration-sisu-valid-until", { end })
  }
  return t("credit-registration-sisu-valid-always")
}

const SUBJECT_KEYS = {
  course_code: "credit-registration-sisu-subject-course-code",
  course_unit_version: "credit-registration-sisu-subject-course-unit-version",
  completion_method: "credit-registration-sisu-subject-completion-method",
  assessment_item: "credit-registration-sisu-subject-assessment-item",
  realisation: "credit-registration-sisu-subject-realisation",
  open_university_product: "credit-registration-sisu-subject-open-university-product",
  credit_unit: "credit-registration-sisu-subject-credit-unit",
} as const satisfies Record<SisuSubjectKind, string>

/** What a finding is about, split into the kind ("Product") and what names it, for the Subject column. */
export interface SisuSubjectLabel {
  kind: string
  /** An id or a validity; `null` when the kind says it all. */
  name: string | null
}

/**
 * Labels a finding's subject. A version is named by its validity, a completion method by its local
 * id (the part after `#`), and a module by `moduleName` when the caller knows it.
 */
export const sisuSubjectLabel = (
  t: CreditRegistrationTFunction,
  subject: {
    subjectKind: SisuSubjectKind
    subjectId: string
    subjectValidity?: SisuValidityPeriod | null | undefined
  },
  moduleName?: string | null,
): SisuSubjectLabel => {
  const kind = translateKey(t, widenedLookup(SUBJECT_KEYS, subject.subjectKind) ?? "")
  switch (subject.subjectKind) {
    case "course_unit_version":
      return {
        kind,
        name: subject.subjectValidity
          ? sisuValidityLabel(t, subject.subjectValidity)
          : subject.subjectId,
      }
    case "completion_method":
      return { kind, name: subject.subjectId.split("#").at(-1) ?? subject.subjectId }
    case "credit_unit":
      return { kind, name: moduleName ?? null }
    case "course_code":
      return { kind, name: null }
    default:
      return { kind, name: subject.subjectId }
  }
}

/** Where a course code's Sisu setup stands, as one status. */
export type SisuSetupState =
  | { kind: "not_checked" }
  | { kind: "not_in_sisu" }
  | { kind: "could_not_check" }
  | { kind: "problems"; count: number }
  | { kind: "ok" }

/**
 * A code's status from its last check outcome and its confirmed problem count. A failed check keeps
 * showing as failed even with problems from the last good one, since those may be out of date.
 */
export const sisuSetupState = (
  outcome: SisuCatalogCheckOutcome | null | undefined,
  confirmedProblemCount: number,
): SisuSetupState => {
  switch (outcome) {
    case "not_in_sisu":
      return { kind: "not_in_sisu" }
    case "could_not_check":
      return { kind: "could_not_check" }
    case "checked":
      return confirmedProblemCount > 0
        ? { kind: "problems", count: confirmedProblemCount }
        : { kind: "ok" }
    default:
      return { kind: "not_checked" }
  }
}

/** Suotar's enrolment `kind` for a degree student; every other kind is open university. */
export const isDegreeKind = (kind: string): boolean => kind.toLowerCase() === "degree"

/** "Degree" or "Open university"; "Not known" before the registration has an enrolment. */
export const enrolmentKindLabel = (
  t: CreditRegistrationTFunction,
  kind: string | null | undefined,
): string => {
  if (!kind) {
    return t("credit-registration-sisu-not-known")
  }
  return isDegreeKind(kind)
    ? t("credit-registration-sisu-enrolment-kind-degree")
    : t("credit-registration-sisu-enrolment-kind-open-university")
}

/** How many degree methods a version has and who picks one, e.g. "2, the student selects one". */
export const degreeMethodsLabel = (
  t: CreditRegistrationTFunction,
  selection: DegreeMethodSelection | null | undefined,
): string => {
  if (!selection) {
    return t("credit-registration-sisu-not-known")
  }
  const count = selection.degree_method_count
  if (count === 0) {
    return t("credit-registration-sisu-degree-methods-none")
  }
  return selection.has_unambiguous_degree_method
    ? t("credit-registration-sisu-degree-methods-sisu-selects", { count })
    : t("credit-registration-sisu-degree-methods-student-selects", { count })
}

/** One sentence on why a partly registered row may be stuck, as far as the stored catalog tells. */
export const sisuCauseText = (t: CreditRegistrationTFunction, cause: SisuRowCause): string => {
  switch (cause.cause) {
    case "known_problem":
      return t("credit-registration-sisu-cause-known-problem")
    case "awaiting_study_plan":
      return t("credit-registration-sisu-cause-awaiting-study-plan")
    case "unknown":
      return t("credit-registration-sisu-cause-unknown")
  }
}
