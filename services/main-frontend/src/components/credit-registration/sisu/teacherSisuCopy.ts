import type { SisuCatalogCheck, SisuSetupProblem } from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"
import { translateKey, widenedLookup } from "../labelFrom"

/**
 * What each confirmed check means for students, as a teacher reads it. Informational checks are
 * `null`: teachers never see them. Typed over every check so a new one fails tsc until decided.
 */
const TEACHER_PROBLEM_KEYS = {
  open_university_method_not_automatic:
    "credit-registration-teacher-sisu-open-university-method-not-automatic",
  degree_method_not_automatic: "credit-registration-teacher-sisu-degree-method-not-automatic",
  no_responsible_teacher: "credit-registration-teacher-sisu-no-responsible-teacher",
  course_unit_not_active: "credit-registration-teacher-sisu-course-unit-not-active",
  assessment_item_not_active: "credit-registration-teacher-sisu-assessment-item-not-active",
  no_live_realisation: "credit-registration-teacher-sisu-no-live-realisation",
  tracked_realisation_ended: "credit-registration-teacher-sisu-tracked-realisation-ended",
  product_on_other_version: "credit-registration-teacher-sisu-product-on-other-version",
  module_grade_scale_mismatch: "credit-registration-teacher-sisu-module-grade-scale-mismatch",
  method_credits_mismatch: "credit-registration-teacher-sisu-method-credits-mismatch",
  open_university_method_without_product: null,
  product_excludes_live_realisation: null,
  product_validity_ends_soon: null,
  course_unit_not_approved: null,
  borrowed_assessment_item: null,
  grade_scale_differs: null,
  study_field_count: null,
  no_responsible_organisation: null,
  assessment_item_in_several_versions: null,
  live_versions_differ: null,
  realisation_on_old_version: null,
  several_course_unit_groups: null,
  realisation_coverage_gap: null,
  no_continuous_enrolment: null,
  enrolment_ends_early: null,
  realisation_without_teacher: null,
  realisation_shared: null,
  course_unit_in_cooperation_network: null,
  realisation_in_cooperation_network: null,
  study_group_required: null,
  unexpected_realisation: null,
  module_credits_outside_assessment_item: null,
  attainment_language_not_allowed: null,
  assessment_item_used_by_other_course_unit: null,
  method_needs_other_assessment_items: null,
} as const satisfies Record<SisuCatalogCheck, string | null>

const TEACHER_PROBLEM_FALLBACK_KEY = "credit-registration-teacher-sisu-other-problem"

/** Where in the module's settings a problem the teacher can fix is fixed. */
export type TeacherFixSetting = "grading" | "module"

/** The module setting that fixes a check the teacher can fix, and the button that opens it. */
const TEACHER_FIX_KEYS = {
  module_grade_scale_mismatch: {
    setting: "grading",
    fix: "credit-registration-teacher-sisu-fix-in-grading",
    action: "credit-registration-teacher-sisu-edit-grading",
  },
} as const satisfies Partial<
  Record<SisuCatalogCheck, { setting: TeacherFixSetting; fix: string; action: string }>
>

const TEACHER_FIX_FALLBACK_KEYS = {
  setting: "module",
  fix: "credit-registration-teacher-sisu-fix-in-module-settings",
  action: "credit-registration-teacher-sisu-edit-module",
} as const

const teacherFixKeys = (checkId: string) =>
  widenedLookup(TEACHER_FIX_KEYS, checkId) ?? TEACHER_FIX_FALLBACK_KEYS

/** Whether the teacher can fix the problem in the module's own settings. */
export const isFixableInModuleSettings = (problem: SisuSetupProblem): boolean =>
  problem.spec.fixed_by === "course_module_settings"

/** The setting that fixes a problem the teacher can fix. */
export const teacherFixSetting = (checkId: string): TeacherFixSetting =>
  teacherFixKeys(checkId).setting

/** One sentence on what the problem does to students, with no Sisu ids and no one else to ask. */
export const teacherSisuProblemText = (t: CreditRegistrationTFunction, checkId: string): string =>
  translateKey(t, widenedLookup(TEACHER_PROBLEM_KEYS, checkId) ?? TEACHER_PROBLEM_FALLBACK_KEY)

/** Where in the module settings a fixable problem is fixed, and the label of the button there. */
export const teacherSisuFix = (
  t: CreditRegistrationTFunction,
  checkId: string,
): { fix: string; action: string } => {
  const keys = teacherFixKeys(checkId)
  return { fix: translateKey(t, keys.fix), action: translateKey(t, keys.action) }
}
