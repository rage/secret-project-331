import type {
  CompletionMethod,
  CreditRegistrationRoute,
  ExamRequirement,
} from "@/generated/api/types.generated"

import type {
  ExamLocation,
  ModuleCompletionSettings,
  RequirementScope,
} from "./moduleCompletionSettings"

/** "By requirements" and "By the exam" are one option; which one depends on the exam. */
export type PassMethod = "not_decided" | "automatic" | "teacher_adds"

/** The module editor's own fields: the completion settings as the form asks for them. */
export interface CourseModuleFormState {
  name: string | null
  /** Chapter numbers as the select holds them. */
  starts: string
  ends: string
  exam_required: "yes" | "no"
  /** Empty until the teacher picks one. */
  exam_location: ExamLocation | ""
  exam_location_description: string
  pass_method: PassMethod
  requirement_scope: RequirementScope
  /** Whether points are required, module-wide or per chapter depending on `requirement_scope`. */
  requires_points: boolean
  number_of_points_treshold: number | null
  chapter_points_percentage_threshold: number | null
  requires_exercises: boolean
  number_of_exercises_attempted_treshold: number | null
  chapter_exercises_attempted_percentage_threshold: number | null
  chapter_unlock_points_percentage: number | null
  credit_registration_route: CreditRegistrationRoute
  certification_enabled: boolean
  uh_course_code: string
  ects_credits: number | null
  completion_registration_link_override: string
}

/** What the module editor hands back. */
export interface CourseModuleFormFields extends ModuleCompletionSettings {
  name: string | null
  starts: number
  ends: number
}

/** The editor's starting values for a module spanning chapters `starts` to `ends`. */
export const formStateOf = (
  module: ModuleCompletionSettings & { name: string | null },
  starts: number,
  ends: number,
): CourseModuleFormState => {
  const method = module.completion_method
  const isPerChapter = module.requirement_scope === "per_chapter"
  return {
    name: module.name,
    starts: String(starts),
    ends: String(ends),
    exam_required: module.exam_requirement === "none" ? "no" : "yes",
    exam_location: module.exam_requirement === "none" ? "" : module.exam_requirement,
    exam_location_description: module.exam_location_description ?? "",
    pass_method: method === "by_requirements" || method === "by_exam" ? "automatic" : method,
    requirement_scope: module.requirement_scope,
    requires_points: isPerChapter
      ? module.chapter_points_percentage_threshold !== null
      : module.number_of_points_treshold !== null,
    number_of_points_treshold: module.number_of_points_treshold,
    chapter_points_percentage_threshold: module.chapter_points_percentage_threshold,
    requires_exercises: isPerChapter
      ? module.chapter_exercises_attempted_percentage_threshold !== null
      : module.number_of_exercises_attempted_treshold !== null,
    number_of_exercises_attempted_treshold: module.number_of_exercises_attempted_treshold,
    chapter_exercises_attempted_percentage_threshold:
      module.chapter_exercises_attempted_percentage_threshold,
    chapter_unlock_points_percentage: module.chapter_unlock_points_percentage,
    credit_registration_route: module.credit_registration_route,
    certification_enabled: module.certification_enabled,
    uh_course_code: module.uh_course_code ?? "",
    ects_credits: module.ects_credits,
    completion_registration_link_override: module.completion_registration_link_override ?? "",
  }
}

/** The exam requirement the two exam questions amount to. */
export const examRequirementOf = (
  state: Pick<CourseModuleFormState, "exam_required" | "exam_location">,
): ExamRequirement =>
  state.exam_required === "no" || state.exam_location === "" ? "none" : state.exam_location

const trimmedOrNull = (value: string): string | null => value.trim() || null

/**
 * The settings the editor's answers amount to; thresholds are dropped unless students pass by
 * them, and only the chosen scope's thresholds are kept.
 */
export const formFieldsOf = (state: CourseModuleFormState): CourseModuleFormFields => {
  const exam_requirement = examRequirementOf(state)
  const isAutomatic = state.pass_method === "automatic"
  const isOverall = isAutomatic && state.requirement_scope === "overall"
  const isPerChapter = isAutomatic && state.requirement_scope === "per_chapter"
  const completion_method: CompletionMethod =
    state.pass_method !== "automatic"
      ? state.pass_method
      : exam_requirement === "platform"
        ? "by_exam"
        : "by_requirements"
  return {
    name: state.name,
    starts: Number(state.starts),
    ends: Number(state.ends),
    completion_method,
    requirement_scope: isPerChapter ? "per_chapter" : "overall",
    number_of_points_treshold:
      isOverall && state.requires_points ? state.number_of_points_treshold : null,
    number_of_exercises_attempted_treshold:
      isOverall && state.requires_exercises ? state.number_of_exercises_attempted_treshold : null,
    chapter_points_percentage_threshold:
      isPerChapter && state.requires_points ? state.chapter_points_percentage_threshold : null,
    chapter_exercises_attempted_percentage_threshold:
      isPerChapter && state.requires_exercises
        ? state.chapter_exercises_attempted_percentage_threshold
        : null,
    chapter_unlock_points_percentage: state.chapter_unlock_points_percentage,
    exam_requirement,
    exam_location_description:
      exam_requirement === "elsewhere" ? trimmedOrNull(state.exam_location_description) : null,
    credit_registration_route: state.credit_registration_route,
    uh_course_code: trimmedOrNull(state.uh_course_code),
    ects_credits: state.ects_credits,
    completion_registration_link_override: trimmedOrNull(
      state.completion_registration_link_override,
    ),
    certification_enabled: state.certification_enabled,
  }
}

/**
 * Passing by requirements with none chosen, which would pass everyone. An exam on this platform
 * is a requirement of its own, so passing by it needs none.
 */
export const lacksRequirement = (
  state: Pick<
    CourseModuleFormState,
    "pass_method" | "exam_required" | "exam_location" | "requires_points" | "requires_exercises"
  >,
): boolean =>
  state.pass_method === "automatic" &&
  examRequirementOf(state) !== "platform" &&
  !state.requires_points &&
  !state.requires_exercises
