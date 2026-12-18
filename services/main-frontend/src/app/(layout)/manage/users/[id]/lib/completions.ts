import { registersCredits } from "@/components/credit-registration/registersCredits"
import type {
  CourseCreditRegistration,
  CourseEnrollmentInfo,
  CourseModuleCompletion,
  CourseModuleInfo,
} from "@/generated/api/types.generated"

/**
 * Distinct modules passed in this course, restricted to modules that still exist — a completion for
 * a deleted module must not push the count past the total ("2 of 1 modules").
 */
export function completedModuleCount(enrollment: CourseEnrollmentInfo): number {
  const existingModuleIds = new Set(enrollment.course_modules.map((m) => m.id))
  return new Set(
    enrollment.course_module_completions
      .filter((c) => c.passed && existingModuleIds.has(c.course_module_id))
      .map((c) => c.course_module_id),
  ).size
}

/** Total completions across the given courses still awaiting cheating review (hidden from the student). */
export function awaitingReviewCount(enrollments: CourseEnrollmentInfo[]): number {
  return enrollments.reduce((sum, e) => sum + e.course_module_completions_needing_review, 0)
}

type ModuleFacts = Pick<
  CourseModuleInfo,
  "id" | "order_number" | "uh_course_code" | "ects_credits" | "credit_registration_route"
>
type CompletionFacts = Pick<
  CourseModuleCompletion,
  "course_module_id" | "passed" | "eligible_for_ects"
>

/** Course codes of the modules the student has passed, in module order and without repeats. */
export function completedModuleCourseCodes(
  modules: ModuleFacts[],
  completions: CompletionFacts[],
): string[] {
  const passedModuleIds = new Set(
    completions.filter((c) => c.passed).map((c) => c.course_module_id),
  )
  const codes = modules
    .filter((m) => passedModuleIds.has(m.id))
    .toSorted((a, b) => a.order_number - b.order_number)
    .flatMap((m) => (m.uh_course_code?.trim() ? [m.uh_course_code.trim()] : []))
  return [...new Set(codes)]
}

/** Credits of one course, as summed by `registeredCredits`. */
export interface RegisteredCredits {
  registered: number
  /** Zero when nothing the student completed can go to Sisu. */
  registrable: number
}

/**
 * How many of the credits the student has earned in a course are in Sisu.
 *
 * A module counts towards `registrable` once a passed completion that is eligible for credits
 * exists on a module that registers credits, held for review or not, and towards `registered` once
 * its live registration says registered, which includes a credit Sisu holds as a partial
 * attainment. A registered module counts the credits sent to Sisu, in both totals so the first
 * never exceeds the second; any other module counts its current credits, and is left out when it
 * has none set.
 */
export function registeredCredits(
  modules: ModuleFacts[],
  completions: CompletionFacts[],
  registrationByModuleId: ReadonlyMap<
    string,
    Pick<CourseCreditRegistration, "student_facing_status" | "credits">
  >,
): RegisteredCredits {
  let registered = 0
  let registrable = 0
  for (const courseModule of modules) {
    const registration = registrationByModuleId.get(courseModule.id)
    if (registration?.student_facing_status === "registered") {
      const sent = registration.credits ?? courseModule.ects_credits ?? 0
      registered += sent
      registrable += sent
      continue
    }
    const credits = courseModule.ects_credits
    const canRegister =
      credits !== null &&
      credits !== undefined &&
      registersCredits(courseModule) &&
      completions.some(
        (c) => c.course_module_id === courseModule.id && c.passed && c.eligible_for_ects,
      )
    if (canRegister) {
      registrable += credits
    }
  }
  return { registered, registrable }
}

/** What a completion's final grade cell says. */
export type FinalGrade = { kind: "grade"; grade: number } | { kind: "pass" } | { kind: "fail" }

export function finalGrade(
  completion: Pick<CourseModuleCompletion, "grade" | "passed">,
): FinalGrade {
  if (completion.grade !== null && completion.grade !== undefined) {
    return { kind: "grade", grade: completion.grade }
  }
  return completion.passed ? { kind: "pass" } : { kind: "fail" }
}

/** Why a completion has no credit registration, as far as the completion itself tells. */
export type MissingRegistrationReason = "awaiting_review" | "not_eligible"

/** Null when the completion itself is fine, e.g. when its module does not register credits. */
export function missingRegistrationReason(
  completion: Pick<CourseModuleCompletion, "needs_to_be_reviewed" | "eligible_for_ects" | "passed">,
): MissingRegistrationReason | null {
  if (completion.needs_to_be_reviewed) {
    return "awaiting_review"
  }
  if (!completion.passed || !completion.eligible_for_ects) {
    return "not_eligible"
  }
  return null
}
