/**
 * @jest-environment jsdom
 */

"use client"

import { jest } from "@jest/globals"
import type { ComponentType } from "react"
import { act, createElement } from "react"
import { createRoot } from "react-dom/client"

import type { ExerciseAttributes } from "@/blocks/Exercise"

const COURSE_ID = "course-1"

await jest.unstable_mockModule("@wordpress/block-editor", () => ({
  useBlockProps: () => ({}),
}))
await jest.unstable_mockModule("@/utils/Gutenberg/RegisteredInnerBlocks", () => ({
  default: () => null,
}))
await jest.unstable_mockModule("@/components/PeerReviewEditor", () => ({ default: () => null }))
await jest.unstable_mockModule("@/generated/api/@tanstack/react-query.generated", () => ({
  getCmsCourseOptions: () => ({
    queryKey: ["course"],
    queryFn: () => ({ chapter_locking_enabled: true }),
  }),
  getCmsCourseChapterPointsRequirementOptions: () => ({
    queryKey: ["points"],
    queryFn: () => ({ chapters_need_points: false }),
  }),
}))
await jest.unstable_mockModule("@/utils/useCmsTranslation", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: {}, ready: true }),
}))

const { QueryClient, QueryClientProvider } = await import("@tanstack/react-query")
const { default: ExerciseBlockContext } = await import("@/contexts/ExerciseBlockContext")
const { default: PageContext } = await import("@/contexts/PageContext")
const { default: ExerciseSettingsEditor } =
  await import("@/blocks/Exercise/ExerciseSettings/ExerciseSettingsEditor")

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const settingsText = async (usesLtiTool: boolean) => {
  const container = document.createElement("div")
  document.body.append(container)
  const root = createRoot(container)
  const attributes = {
    id: "exercise-1",
    name: "Simulation",
    score_maximum: 5,
    teacher_reviews_answer_after_locking: true,
    uses_lti_tool: usesLtiTool,
  } as ExerciseAttributes
  const page = { page: { course_id: COURSE_ID } }
  await act(() => {
    root.render(
      createElement(
        QueryClientProvider,
        { client: new QueryClient() },
        createElement(
          PageContext.Provider as unknown as ComponentType<Record<string, unknown>>,
          { value: page },
          createElement(
            ExerciseBlockContext.Provider,
            { value: { attributes, setAttributes: jest.fn() } },
            createElement(ExerciseSettingsEditor),
          ),
        ),
      ),
    )
  })
  // The queries start once the render above is done.
  await act(async () => {
    await new Promise((resolve) => {
      setTimeout(resolve, 20)
    })
  })
  const text = container.textContent
  await act(() => {
    root.unmount()
  })
  container.remove()
  return text
}

const TRIES_AND_REVIEWS = [
  "limit-number-of-tries",
  "tries-per-slide",
  "peer-and-self-review-configuration",
]
const SHARED = ["exercise-name", "exercise-max-points", "teacher-reviews-answer-after-locking"]

describe("Exercise settings", () => {
  it("leaves out tries and peer review for an exercise of an external tool", async () => {
    const text = await settingsText(true)
    for (const setting of SHARED) {
      expect(text).toContain(setting)
    }
    for (const setting of TRIES_AND_REVIEWS) {
      expect(text).not.toContain(setting)
    }
  })

  it("has them for other exercises", async () => {
    const text = await settingsText(false)
    for (const setting of [...SHARED, ...TRIES_AND_REVIEWS]) {
      expect(text).toContain(setting)
    }
  })
})
