import type { CompletionPolicy } from "@/generated/api/types.generated"

import { formFieldsOf, formStateOf } from "../moduleCompletionForm"
import {
  completionPolicyOf,
  NEW_MODULE_COMPLETION_SETTINGS,
  settingsOfPolicy,
} from "../moduleCompletionSettings"

const MODULE_ID = "module-1"

const PER_CHAPTER_POLICY: CompletionPolicy = {
  method: "by_requirements",
  course_module_id: MODULE_ID,
  number_of_points_treshold: null,
  number_of_exercises_attempted_treshold: null,
  per_chapter: { points_percentage: 25, exercises_attempted_percentage: 50 },
}

const OVERALL_POLICY: CompletionPolicy = {
  method: "by_requirements",
  course_module_id: MODULE_ID,
  number_of_points_treshold: 10,
  number_of_exercises_attempted_treshold: null,
}

describe("completion policy round trip", () => {
  it("keeps a per-chapter policy per chapter", () => {
    const settings = settingsOfPolicy(PER_CHAPTER_POLICY)

    expect(settings).toMatchObject({
      requirement_scope: "per_chapter",
      chapter_points_percentage_threshold: 25,
      chapter_exercises_attempted_percentage_threshold: 50,
    })
    expect(completionPolicyOf(MODULE_ID, settings)).toEqual(PER_CHAPTER_POLICY)
  })

  it("keeps an overall policy without per-chapter requirements", () => {
    const settings = settingsOfPolicy(OVERALL_POLICY)

    expect(settings.requirement_scope).toBe("overall")
    expect(completionPolicyOf(MODULE_ID, settings)).toEqual(OVERALL_POLICY)
  })

  it("keeps a per-chapter policy through the module editor unchanged", () => {
    const moduleSettings = {
      ...NEW_MODULE_COMPLETION_SETTINGS,
      ...settingsOfPolicy(PER_CHAPTER_POLICY),
      name: null,
    }

    const fields = formFieldsOf(formStateOf(moduleSettings, 1, 3))

    expect(completionPolicyOf(MODULE_ID, fields)).toEqual(PER_CHAPTER_POLICY)
  })

  it("drops the other scope's thresholds when the teacher switches scope", () => {
    const moduleSettings = {
      ...NEW_MODULE_COMPLETION_SETTINGS,
      ...settingsOfPolicy(OVERALL_POLICY),
      name: null,
    }
    const state = {
      ...formStateOf(moduleSettings, 1, 3),
      requirement_scope: "per_chapter" as const,
      chapter_points_percentage_threshold: 30,
    }

    const fields = formFieldsOf(state)

    expect(fields.number_of_points_treshold).toBeNull()
    expect(completionPolicyOf(MODULE_ID, fields)).toEqual({
      method: "by_requirements",
      course_module_id: MODULE_ID,
      number_of_points_treshold: null,
      number_of_exercises_attempted_treshold: null,
      per_chapter: { points_percentage: 30, exercises_attempted_percentage: null },
    })
  })

  it("keeps the unlock percentage whatever the completion method", () => {
    const moduleSettings = {
      ...NEW_MODULE_COMPLETION_SETTINGS,
      chapter_unlock_points_percentage: 40,
      name: null,
    }

    expect(formFieldsOf(formStateOf(moduleSettings, 1, 1)).chapter_unlock_points_percentage).toBe(
      40,
    )
  })
})
