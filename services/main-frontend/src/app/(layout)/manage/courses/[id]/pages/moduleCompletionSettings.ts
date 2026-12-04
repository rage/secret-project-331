import type {
  CompletionMethod,
  CompletionPolicy,
  CreditRegistrationRoute,
  ExamRequirement,
} from "@/generated/api/types.generated"

/** Whether a module's thresholds count over the whole module or in every chapter with exercises. */
export type RequirementScope = "overall" | "per_chapter"

/** A module's completion and credit settings as the modules page stages them before saving. */
export interface ModuleCompletionSettings {
  completion_method: CompletionMethod
  requirement_scope: RequirementScope
  /** Module-wide; set only when `requirement_scope` is `overall`. */
  number_of_points_treshold: number | null
  number_of_exercises_attempted_treshold: number | null
  /** 1–100; set only when `requirement_scope` is `per_chapter`. */
  chapter_points_percentage_threshold: number | null
  chapter_exercises_attempted_percentage_threshold: number | null
  /** 1–100 of a chapter's points needed to open the chapters after it; `null` for none. */
  chapter_unlock_points_percentage: number | null
  exam_requirement: ExamRequirement
  exam_location_description: string | null
  credit_registration_route: CreditRegistrationRoute
  uh_course_code: string | null
  ects_credits: number | null
  completion_registration_link_override: string | null
  certification_enabled: boolean
}

/** What a module starts with: nothing decided, so nobody passes until the teacher chooses. */
export const NEW_MODULE_COMPLETION_SETTINGS: ModuleCompletionSettings = {
  completion_method: "not_decided",
  requirement_scope: "overall",
  number_of_points_treshold: null,
  number_of_exercises_attempted_treshold: null,
  chapter_points_percentage_threshold: null,
  chapter_exercises_attempted_percentage_threshold: null,
  chapter_unlock_points_percentage: null,
  exam_requirement: "none",
  exam_location_description: null,
  credit_registration_route: "platform",
  uh_course_code: null,
  ects_credits: null,
  completion_registration_link_override: null,
  certification_enabled: false,
}

/** Where the form's "Where will the exam be held?" answer can point. */
export type ExamLocation = Exclude<ExamRequirement, "none">

/** The settings `completionPolicyOf` and `settingsOfPolicy` translate. */
export type CompletionPolicySettings = Pick<
  ModuleCompletionSettings,
  | "completion_method"
  | "requirement_scope"
  | "number_of_points_treshold"
  | "number_of_exercises_attempted_treshold"
  | "chapter_points_percentage_threshold"
  | "chapter_exercises_attempted_percentage_threshold"
>

/** The completion method a module with these settings has, with its thresholds. */
export const completionPolicyOf = (
  courseModuleId: string,
  settings: CompletionPolicySettings,
): CompletionPolicy => {
  const method = settings.completion_method
  if (method !== "by_requirements" && method !== "by_exam") {
    return { method }
  }
  if (settings.requirement_scope === "per_chapter") {
    return {
      method,
      course_module_id: courseModuleId,
      number_of_points_treshold: null,
      number_of_exercises_attempted_treshold: null,
      per_chapter: {
        points_percentage: settings.chapter_points_percentage_threshold,
        exercises_attempted_percentage: settings.chapter_exercises_attempted_percentage_threshold,
      },
    }
  }
  return {
    method,
    course_module_id: courseModuleId,
    number_of_points_treshold: settings.number_of_points_treshold,
    number_of_exercises_attempted_treshold: settings.number_of_exercises_attempted_treshold,
  }
}

/** The settings a saved `CourseModule` carries, flattened. */
export const settingsOfPolicy = (policy: CompletionPolicy): CompletionPolicySettings => {
  if (policy.method !== "by_requirements" && policy.method !== "by_exam") {
    return {
      completion_method: policy.method,
      requirement_scope: "overall",
      number_of_points_treshold: null,
      number_of_exercises_attempted_treshold: null,
      chapter_points_percentage_threshold: null,
      chapter_exercises_attempted_percentage_threshold: null,
    }
  }
  const perChapter = policy.per_chapter ?? null
  return {
    completion_method: policy.method,
    requirement_scope: perChapter ? "per_chapter" : "overall",
    number_of_points_treshold: policy.number_of_points_treshold ?? null,
    number_of_exercises_attempted_treshold: policy.number_of_exercises_attempted_treshold ?? null,
    chapter_points_percentage_threshold: perChapter?.points_percentage ?? null,
    chapter_exercises_attempted_percentage_threshold:
      perChapter?.exercises_attempted_percentage ?? null,
  }
}
