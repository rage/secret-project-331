/**
 * @jest-environment jsdom
 */

"use client"

import { jest } from "@jest/globals"
import type React from "react"
import { act, createElement, useState } from "react"
import { createRoot } from "react-dom/client"

import type { ExerciseAttributes } from "@/blocks/Exercise"
import type { ExerciseTaskAttributes } from "@/blocks/Exercise/ExerciseTask/ExerciseTaskEditor"
import type { LtiToolLinkPickerProps } from "@/components/lti/LtiToolLinkPicker"
import type { Page } from "@/generated/api"

const CHOICE = "exercise-external-tool"

let availableTools: unknown[]
const fetchTools = jest.fn(() => availableTools)
let savedBlocks: unknown[]
let blockCounts: Record<string, number>
let picker: LtiToolLinkPickerProps | null
let ltiIsOn: boolean

await jest.unstable_mockModule("@wordpress/block-editor", () => ({
  useBlockProps: (props: Record<string, unknown> = {}) => props,
}))
await jest.unstable_mockModule("@wordpress/data", () => ({
  useSelect: (select: (store: () => unknown) => unknown) =>
    select(() => ({
      getBlockRootClientId: (id: string) => ({ task: "slide", slide: "slides" })[id] ?? null,
      getBlockCount: (id: string) => blockCounts[id],
    })),
}))
await jest.unstable_mockModule("@/utils/Gutenberg/RegisteredInnerBlocks", () => ({
  default: () => null,
}))
await jest.unstable_mockModule("@/blocks/Exercise/ExerciseTask/ChooseExerciseTaskType", () => ({
  default: () => "exercise-services",
}))
await jest.unstable_mockModule("@/blocks/Exercise/ExerciseTask/IFrameEditor", () => ({
  default: () => null,
}))
await jest.unstable_mockModule("@/components/lti/LtiToolLinkPicker", () => ({
  default: (props: LtiToolLinkPickerProps) => {
    picker = props
    return "tool-picker"
  },
}))
await jest.unstable_mockModule("@/generated/api/@tanstack/react-query.generated", () => ({
  getCmsLtiAvailableToolsOptions: () => ({ queryKey: ["tools"], queryFn: fetchTools }),
  getLtiStatusOptions: () => ({ queryKey: ["status"], queryFn: () => ({ enabled: ltiIsOn }) }),
}))
await jest.unstable_mockModule("@/hooks/useAllExerciseServices", () => ({
  default: () => ({ data: [], isFetching: false, isError: false, refetch: () => {} }),
}))
await jest.unstable_mockModule("@/utils/useCmsTranslation", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: {}, ready: true }),
}))

const { QueryClient, QueryClientProvider } = await import("@tanstack/react-query")
const { default: CourseContext } = await import("@/contexts/CourseContext")
const { default: ExerciseBlockContext } = await import("@/contexts/ExerciseBlockContext")
const { default: PageContext } = await import("@/contexts/PageContext")
const { default: ExerciseTaskEditor } =
  await import("@/blocks/Exercise/ExerciseTask/ExerciseTaskEditor")

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const setExercise = jest.fn()
const setTask = jest.fn()

const Editor = ({ initial }: { initial: Partial<ExerciseTaskAttributes> }) => {
  const [attributes, setAttributes] = useState({
    id: "task-1",
    exercise_type: "",
    private_spec: null,
    show_editor: true,
    ...initial,
  })
  const props = {
    attributes,
    clientId: "task",
    setAttributes: (changes: Partial<ExerciseTaskAttributes>) => {
      setTask(changes)
      setAttributes((previous) => ({ ...previous, ...changes }))
    },
  } as unknown as React.ComponentProps<typeof ExerciseTaskEditor>
  return createElement(ExerciseTaskEditor, props)
}

let unmount: () => void

const mount = async (initial: Partial<ExerciseTaskAttributes> = {}, courseId = "course-1") => {
  const container = document.createElement("div")
  document.body.append(container)
  const root = createRoot(container)
  unmount = () => {
    root.unmount()
    container.remove()
  }
  const exercise = { id: "exercise-1" } as ExerciseAttributes
  const page = { content: savedBlocks } as Page
  await act(() => {
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <CourseContext.Provider value={courseId ? { courseId } : null}>
          <PageContext.Provider value={{ page }}>
            <ExerciseBlockContext.Provider
              value={{ attributes: exercise, setAttributes: setExercise }}
            >
              <Editor initial={initial} />
            </ExerciseBlockContext.Provider>
          </PageContext.Provider>
        </CourseContext.Provider>
      </QueryClientProvider>,
    )
  })
  // The query starts once the render above is done.
  await act(async () => {
    await new Promise((resolve) => {
      setTimeout(resolve, 0)
    })
  })
  return container
}

const choice = (container: HTMLElement) =>
  [...container.querySelectorAll("button")].find((button) => button.textContent?.includes(CHOICE))

beforeEach(() => {
  availableTools = [{ name: "Simulator" }]
  savedBlocks = []
  blockCounts = { slide: 1, slides: 1 }
  picker = null
  ltiIsOn = true
  setExercise.mockClear()
  setTask.mockClear()
  fetchTools.mockClear()
})

afterEach(async () => {
  await act(() => unmount())
})

describe("The external tool of an exercise", () => {
  it("is chosen for a new exercise and stored in the task", async () => {
    const container = await mount()
    expect(container.textContent).toContain("exercise-services")
    await act(() => choice(container)?.click())

    expect(setExercise).toHaveBeenCalledWith({
      uses_lti_tool: true,
      limit_number_of_tries: false,
      needs_peer_review: false,
      needs_self_review: false,
      teacher_reviews_answer_after_locking: false,
    })
    expect(setTask).toHaveBeenLastCalledWith({ exercise_type: "lti-tool" })
    expect(container.textContent).toContain("tool-picker")
    expect(picker).toMatchObject({ courseId: "course-1", placement: "exercise", linkId: null })

    await act(() => picker?.onLinkIdChange("link-1"))
    expect(setTask).toHaveBeenLastCalledWith({
      private_spec: '{"lti_tool_resource_link_id":"link-1"}',
    })
    expect(picker?.linkId).toBe("link-1")
    await act(() => picker?.onLinkIdChange(null))
    expect(picker?.linkId).toBeNull()
  })

  it("is read from a saved task", async () => {
    await mount({
      exercise_type: "lti-tool",
      private_spec: '{"lti_tool_resource_link_id":"link-2"}',
    })
    expect(picker?.linkId).toBe("link-2")
  })

  it("is kept as it was, but not named, while LTI is off", async () => {
    ltiIsOn = false
    const container = await mount({
      exercise_type: "lti-tool",
      private_spec: '{"lti_tool_resource_link_id":"link-2"}',
    })
    expect(picker).toBeNull()
    expect(container.textContent).toContain("unsupported-block-placeholder-explanation")
    expect(container.textContent).not.toContain(CHOICE)
    expect(setTask).not.toHaveBeenCalled()
  })

  it.each<{ when: string; arrange?: () => void; courseId?: string; fetches?: number }>([
    { when: "in a course without tools", arrange: () => (availableTools = []), fetches: 1 },
    { when: "outside a course", courseId: "" },
    { when: "when the slide has another task", arrange: () => (blockCounts["slide"] = 2) },
    { when: "when the exercise has another slide", arrange: () => (blockCounts["slides"] = 2) },
    {
      when: "when the exercise has been saved",
      arrange: () =>
        (savedBlocks = [{ name: "moocfi/exercise", attributes: { id: "exercise-1" } }]),
    },
  ])("is not offered $when", async ({ arrange, courseId, fetches = 0 }) => {
    arrange?.()
    const container = await mount({}, courseId)
    expect(container.textContent).toContain("exercise-services")
    expect(choice(container)).toBeUndefined()
    expect(fetchTools).toHaveBeenCalledTimes(fetches)
  })
})
