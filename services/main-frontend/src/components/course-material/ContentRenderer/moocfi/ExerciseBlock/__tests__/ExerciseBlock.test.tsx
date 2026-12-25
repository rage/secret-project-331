"use client"

import "@testing-library/jest-dom"
import { announce } from "@react-aria/live-announcer"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react"
import React from "react"

import type {
  CourseMaterialExercise,
  CourseMaterialExerciseTask,
  StudentExerciseSlideSubmissionResult,
} from "@/generated/course-material-api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"
import { DialogProvider } from "@/shared-module/components"
import type { IframeConnectionState } from "@/shared-module/exercise-iframe-host/MessageChannelIFrame"
import type { ExerciseIframeState } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

import ExerciseBlock from ".."

interface FakeIframeProps {
  postThisStateToIFrame: ExerciseIframeState
  onMessageFromIframe: (message: unknown, port: MessagePort) => Promise<void> | void
  onConnectionStateChange?: (state: IframeConnectionState) => void
  onReloadRequested?: () => void
  getAnswerDraft?: () => unknown
  detectLoadFailure?: boolean
  onReady?: () => void
  ref?: React.Ref<{ focusFirstInvalid: () => void; postMessage: (message: unknown) => boolean }>
  title: string
}

const mockIframeProps = new Map<string, FakeIframeProps>()
const mockFocusFirstInvalid = jest.fn<void, [string]>()
/** What the host posted to each task's iframe; returns whether the iframe was connected. */
const mockPostToIframe = jest.fn<boolean, [string, unknown]>()
const mockFetchExercise = jest.fn<Promise<CourseMaterialExercise>, []>()
const mockFetchLocks = jest.fn<Promise<unknown[]>, []>()
const mockPostSubmission = jest.fn()
const mockPostAnswerPaste = jest.fn()
const mockPostSubmissionShare = jest.fn()
const mockRevokeSubmissionShare = jest.fn()
const mockUploadFiles = jest.fn()
const mockCourse: {
  id: string
  chapter_locking_enabled: boolean
  chapters_open_by_points: boolean
} = { id: "course-1", chapter_locking_enabled: false, chapters_open_by_points: false }

let mockLtiIsOn = true
jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: mockLtiIsOn, isLoading: false }),
}))
jest.mock("@react-aria/live-announcer", () => ({ announce: jest.fn() }))

jest.mock("next/navigation", () => ({
  usePathname: () => "/org/uh-cs/courses/course/chapter-1/page-1",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push: jest.fn(), replace: jest.fn(), refresh: jest.fn() }),
}))

jest.mock("jotai", () => ({
  ...jest.requireActual("jotai"),
  useAtomValue: () => ({
    status: "ready",
    error: null,
    page: { id: "page-1" },
    course: mockCourse,
    instance: { id: "instance-1" },
    settings: {
      current_course_instance_id: "instance-1",
      current_course_id: "course-1",
      user_id: "user-1",
    },
    organization: null,
    examData: null,
  }),
}))

// The real modules pull in jotai-tanstack-query, which Jest can't load as ESM.
jest.mock("@/state/course-material", () => ({ courseMaterialAtom: {} }))
jest.mock("@/components/course-material/notifications/UserOnWrongCourseNotification", () => ({
  __esModule: true,
  default: () => null,
}))

jest.mock("@/hooks/course-material/useCourseMaterialExerciseQuery", () => {
  const { useQuery } = jest.requireActual("@tanstack/react-query")
  return {
    __esModule: true,
    isGradingPending: jest.requireActual("@/hooks/course-material/useCourseMaterialExerciseQuery")
      .isGradingPending,
    courseMaterialExerciseQueryKey: (exerciseId: string) => ["exercise", exerciseId],
    default: function useCourseMaterialExerciseQuery(exerciseId: string) {
      return useQuery({ queryKey: ["exercise", exerciseId], queryFn: () => mockFetchExercise() })
    },
  }
})

jest.mock("@/hooks/course-material/useUserChapterLocks", () => {
  const { useQuery } = jest.requireActual("@tanstack/react-query")
  return {
    ...jest.requireActual("@/hooks/course-material/useUserChapterLocks"),
    useUserChapterLocks: function useUserChapterLocks(courseId: string | null) {
      return useQuery({ queryKey: ["locks", courseId], queryFn: () => mockFetchLocks() })
    },
  }
})

jest.mock("@/generated/course-material-api/sdk.generated", () => ({
  getCourseMaterialExercise: () => mockFetchExercise(),
  postSubmission: (...args: unknown[]) => mockPostSubmission(...args),
  postAnswerPaste: (...args: unknown[]) => mockPostAnswerPaste(...args),
  postSubmissionShare: (...args: unknown[]) => mockPostSubmissionShare(...args),
  postStartPeerOrSelfReview: jest.fn(),
}))

jest.mock("@/generated/api/sdk.generated", () => ({
  revokeSubmissionShare: (...args: unknown[]) => mockRevokeSubmissionShare(...args),
}))

jest.mock("@/utils/uploadFilesFromExerciseIframe", () => ({
  uploadFilesForExerciseTaskAnswer: (...args: unknown[]) => mockUploadFiles(...args),
}))

jest.mock("@/components/lti/exercise/LtiExerciseTool", () => ({
  __esModule: true,
  default: ({ exerciseId }: { exerciseId: string }) => <p>tool of {exerciseId}</p>,
}))

jest.mock("@/components/course-material/ContentRenderer", () => ({
  __esModule: true,
  default: () => null,
}))

jest.mock("@/shared-module/common/components/ThrottledChildRenderer", () => ({
  ThrottledChildRenderer: ({
    children,
  }: {
    children: React.ReactNode | ((onReady: () => void) => React.ReactNode)
  }) => (typeof children === "function" ? children(() => {}) : children),
}))

jest.mock("@/shared-module/exercise-iframe-host/MessageChannelIFrame", () => {
  const { createElement, useImperativeHandle } = jest.requireActual("react")
  const FakeMessageChannelIFrame = (props: FakeIframeProps) => {
    const taskId = props.postThisStateToIFrame.exercise_task_id
    mockIframeProps.set(taskId, props)
    useImperativeHandle(props.ref, () => ({
      focusFirstInvalid: () => mockFocusFirstInvalid(taskId),
      postMessage: (message: unknown) => mockPostToIframe(taskId, message),
    }))
    return createElement("div", { "data-testid": `iframe-${taskId}` })
  }
  return { __esModule: true, default: FakeMessageChannelIFrame }
})

const EXERCISE_ID = "exercise-1"

const makeTask = (
  id: string,
  orderNumber: number,
  previousSubmission: CourseMaterialExerciseTask["previous_submission"] = null,
  preparesAnswers = false,
): CourseMaterialExerciseTask =>
  ({
    id,
    order_number: orderNumber,
    exercise_slide_id: "slide-1",
    exercise_iframe_url: "https://plugin.example/iframe",
    prepares_answers: preparesAnswers,
    exercise_service_slug: "survey",
    assignment: [],
    public_spec: { id },
    pseudonumous_user_id: "pseudonymous-1",
    previous_submission: previousSubmission,
    previous_submission_grading: null,
  }) as CourseMaterialExerciseTask

const makeStoredSubmission = (submissionId: string, taskId: string, dataJson: unknown) =>
  ({
    id: submissionId,
    exercise_slide_submission_id: `slide-submission-of-${submissionId}`,
    exercise_task_id: taskId,
    answer_kind: "json",
    data_json: dataJson,
    created_at: "2026-11-01T00:00:00Z",
  }) as unknown as NonNullable<CourseMaterialExerciseTask["previous_submission"]>

const makeExercise = (
  tasks: CourseMaterialExerciseTask[],
  overrides: Partial<CourseMaterialExercise> = {},
): CourseMaterialExercise =>
  ({
    exercise: {
      id: EXERCISE_ID,
      name: "Alusta-arkuus",
      course_id: "course-1",
      chapter_id: null,
      exam_id: null,
      deadline: null,
      score_maximum: 1,
      max_tries_per_slide: null,
      limit_number_of_tries: false,
      needs_peer_review: false,
      needs_self_review: false,
      order_number: 0,
      teacher_reviews_answer_after_locking: false,
    },
    current_exercise_slide: { id: "slide-1", exercise_tasks: tasks },
    exercise_slide_submission_counts: {},
    can_post_submission: true,
    exercise_status: { score_given: null, reviewing_stage: "NotStarted" },
    user_course_instance_exercise_service_variables: [],
    previous_exercise_slide_submission: null,
    peer_or_self_review_config: null,
    should_show_reset_message: null,
    teacher_grading_decision: null,
    ...overrides,
  }) as unknown as CourseMaterialExercise

const withSubmission = (submissionId: string) =>
  makeExercise([
    makeTask("task-1", 0, makeStoredSubmission(submissionId, "task-1", { a: submissionId })),
    makeTask("task-2", 1),
  ])

const makeLtiExercise = (task: Partial<CourseMaterialExerciseTask> = {}) => {
  const exercise = makeExercise([
    {
      ...makeTask("task-1", 0),
      exercise_service_slug: "lti-tool",
      exercise_iframe_url: null,
      ...task,
    },
  ])
  return {
    ...exercise,
    exercise: { ...exercise.exercise, uses_lti_tool: true },
    can_post_submission: false,
  }
}

const createDeferred = <T,>() => {
  const deferred = {} as { promise: Promise<T>; resolve: (value: T) => void }
  deferred.promise = new Promise<T>((resolve) => {
    deferred.resolve = resolve
  })
  return deferred
}

let queryClient: QueryClient

const ExerciseBlockUnderTest = ({ signedIn = true }: { signedIn?: boolean }) => (
  <QueryClientProvider client={queryClient}>
    <LoginStateContext.Provider
      value={{ isLoading: false, signedIn, refresh: () => Promise.resolve() }}
    >
      <DialogProvider>
        <ExerciseBlock
          data={{
            name: "moocfi/exercise",
            clientId: "block-1",
            isValid: true,
            attributes: { id: EXERCISE_ID },
            innerBlocks: [],
          }}
          id="block-1"
          isExam={false}
          dontAllowBlockToBeWiderThanContainerWidth={false}
        />
      </DialogProvider>
    </LoginStateContext.Provider>
  </QueryClientProvider>
)

const renderExerciseBlock = async (exercise: CourseMaterialExercise) => {
  mockFetchExercise.mockResolvedValue(exercise)
  const utils = render(<ExerciseBlockUnderTest />)
  for (const task of exercise.current_exercise_slide.exercise_tasks) {
    await waitFor(() => expect(mockIframeProps.get(task.id)).toBeDefined())
  }
  return utils
}

const iframeOf = (taskId: string): FakeIframeProps => {
  const props = mockIframeProps.get(taskId)
  if (!props) {
    throw new Error(`No iframe rendered for task ${taskId}`)
  }
  return props
}

const reportConnection = (
  taskId: string,
  status: IframeConnectionState["status"],
  details: Partial<IframeConnectionState> = {},
) => {
  act(() => {
    iframeOf(taskId).onConnectionStateChange?.({
      status,
      stage: status === "connected" ? "ready-received" : "mounted",
      elapsedMs: 0,
      reloadCount: 0,
      ...details,
    })
  })
}

const reportAnswer = async (
  taskId: string,
  answer: { data: unknown; valid: boolean; validityMessages?: string[] },
) => {
  reportConnection(taskId, "connected")
  await act(async () => {
    await iframeOf(taskId).onMessageFromIframe(
      { message: "current-state", ...answer },
      {} as unknown as MessagePort,
    )
  })
}

// React Query notifies observers in a `setTimeout(0)` batch.
const flushQueryNotifications = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0)
  })

const refetchQueries = () =>
  act(async () => {
    await queryClient.invalidateQueries()
    await flushQueryNotifications()
  })

const mockFetch = jest.fn((_url: string, _init: RequestInit) =>
  Promise.resolve({ ok: true, status: 204 } as Response),
)

const sentFailureReports = () =>
  mockFetch.mock.calls.map(([url, init]) => {
    expect(url).toBe("/api/v0/errors")
    return JSON.parse(init.body as string)
  })

const submitButton = () => screen.getByRole("button", { name: "submit-button" })

const expectSubmittable = () => expect(submitButton()).toHaveAttribute("aria-disabled", "false")

const expectBlockedBy = (...messages: string[]) => {
  expect(submitButton()).toHaveAttribute("aria-disabled", "true")
  expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual(messages)
}

beforeEach(() => {
  queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  })
  mockIframeProps.clear()
  mockFocusFirstInvalid.mockReset()
  mockPostToIframe.mockReset().mockReturnValue(true)
  mockFetchExercise.mockReset()
  mockFetchLocks.mockReset().mockResolvedValue([])
  mockPostSubmission.mockReset()
  mockPostAnswerPaste.mockReset()
  mockPostSubmissionShare.mockReset()
  mockRevokeSubmissionShare.mockReset()
  mockUploadFiles.mockReset().mockResolvedValue([])
  mockCourse.chapter_locking_enabled = false
  mockCourse.chapters_open_by_points = false
  mockFetch.mockClear()
  global.fetch = mockFetch as unknown as typeof fetch
  jest.mocked(announce).mockClear()
})

afterEach(() => {
  queryClient.clear()
})

describe("ExerciseBlock answers", () => {
  it("enables submit once every task reports a valid answer", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))

    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    expectBlockedBy("submission-blocked-task-loading")

    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    expectSubmittable()
  })

  it("counts a previous submission as a valid answer", async () => {
    await renderExerciseBlock(
      makeExercise([
        makeTask("task-1", 0, makeStoredSubmission("sub-1", "task-1", { a: 1 })),
        makeTask("task-2", 1),
      ]),
    )

    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    expectSubmittable()
  })

  it("keeps captured answers when the exercise is refetched", async () => {
    const exercise = makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)])
    await renderExerciseBlock(exercise)
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })

    mockFetchExercise.mockResolvedValue(
      makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)], {
        exercise_slide_submission_counts: { "other-slide": 1 },
      }),
    )
    await refetchQueries()

    expect(mockFetchExercise).toHaveBeenCalledTimes(2)
    expectSubmittable()
  })

  it("keeps captured answers when the chapter locks arrive later", async () => {
    const locks = createDeferred<unknown[]>()
    mockFetchLocks.mockReset().mockReturnValue(locks.promise)
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })

    await act(async () => {
      locks.resolve([])
      await flushQueryNotifications()
    })

    expectSubmittable()
  })

  it("keeps captured answers when the login state changes", async () => {
    const { rerender } = await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })

    rerender(<ExerciseBlockUnderTest signedIn={false} />)
    rerender(<ExerciseBlockUnderTest signedIn={true} />)

    expectSubmittable()
  })

  it("replaces a captured answer only when the task's previous submission changes", async () => {
    await renderExerciseBlock(withSubmission("sub-1"))
    await reportAnswer("task-1", { data: {}, valid: false })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })

    mockFetchExercise.mockResolvedValue(withSubmission("sub-1"))
    await refetchQueries()
    expectBlockedBy("answer-the-exercise-before-submitting")

    mockFetchExercise.mockResolvedValue(withSubmission("sub-2"))
    await refetchQueries()
    expectSubmittable()
  })

  it("drops a captured answer when a reset removes the task's previous submission", async () => {
    await renderExerciseBlock(withSubmission("sub-1"))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    expectSubmittable()

    mockFetchExercise.mockResolvedValue(
      makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]),
    )
    await refetchQueries()

    expectBlockedBy("answer-the-exercise-before-submitting")
  })

  it("submits the captured answers", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    mockPostSubmission.mockReturnValue(new Promise(() => {}))

    fireEvent.click(submitButton())

    await waitFor(() =>
      expect(mockPostSubmission).toHaveBeenCalledWith(
        expect.objectContaining({
          body: {
            exercise_slide_id: "slide-1",
            exercise_task_submissions: [
              { exercise_task_id: "task-1", answer_kind: "json", data_json: { a: 1 } },
              { exercise_task_id: "task-2", answer_kind: "json", data_json: { b: 2 } },
            ],
          },
        }),
      ),
    )
  })
})

describe("ExerciseBlock blockers", () => {
  it("says a task is loading until its iframe connects", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    expectBlockedBy("submission-blocked-task-loading")

    reportConnection("task-1", "loading")
    expectBlockedBy("submission-blocked-task-loading")

    reportConnection("task-1", "connected")
    expectBlockedBy("answer-the-exercise-before-submitting")
  })

  it("says a part did not load when a task never connects", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })

    reportConnection("task-2", "failed")

    expectBlockedBy("submission-blocked-task-not-loaded")
  })

  it("shows an invalid task's validity messages", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    await reportAnswer("task-1", {
      data: {},
      valid: false,
      validityMessages: ["Answer question 3.", "Answer question 5."],
    })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })

    expectBlockedBy("Answer question 3.", "Answer question 5.")
  })

  it("asks for an answer when an invalid task gives no reason", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: {}, valid: false })

    expectBlockedBy("answer-the-exercise-before-submitting")
  })

  it("shows each blocker once", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    reportConnection("task-1", "failed")
    reportConnection("task-2", "failed")

    expectBlockedBy("submission-blocked-task-not-loaded")
  })
})

describe("ExerciseBlock iframe wiring", () => {
  it("enables load failure detection for exercise tasks", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))

    expect(iframeOf("task-1").detectLoadFailure).toBe(true)
  })

  it("offers the last captured answer as the draft after a reload", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    expect(iframeOf("task-1").getAnswerDraft?.()).toBeUndefined()

    await reportAnswer("task-1", { data: { a: 1 }, valid: false })
    await reportAnswer("task-1", { data: { a: 2 }, valid: true })

    expect(iframeOf("task-1").getAnswerDraft?.()).toEqual({ a: 2 })
    expect(iframeOf("task-2").getAnswerDraft?.()).toBeUndefined()
  })
})

describe("ExerciseBlock jumping to the problem", () => {
  beforeEach(() => {
    Element.prototype.scrollIntoView = jest.fn()
  })

  it("focuses the first failing task on a blocked submit and announces why", async () => {
    jest.useFakeTimers()
    try {
      await renderExerciseBlock(
        makeExercise([makeTask("task-1", 0), makeTask("task-2", 1), makeTask("task-3", 2)]),
      )
      await reportAnswer("task-1", { data: { a: 1 }, valid: true })
      await reportAnswer("task-2", { data: {}, valid: false, validityMessages: ["Answer 3."] })
      reportConnection("task-3", "failed")

      fireEvent.click(submitButton())

      expect(mockFocusFirstInvalid).toHaveBeenCalledTimes(1)
      expect(mockFocusFirstInvalid).toHaveBeenCalledWith("task-2")
      expect(Element.prototype.scrollIntoView).toHaveBeenCalled()
      expect(mockPostSubmission).not.toHaveBeenCalled()
      act(() => {
        jest.runOnlyPendingTimers()
      })
      expect(announce).toHaveBeenCalledWith(
        "Answer 3. submission-blocked-task-not-loaded",
        "polite",
      )
    } finally {
      jest.useRealTimers()
    }
  })

  it("focuses the task a blocker message belongs to when it is clicked", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    reportConnection("task-2", "failed")

    fireEvent.click(screen.getByRole("button", { name: "submission-blocked-task-not-loaded" }))

    expect(mockFocusFirstInvalid).toHaveBeenCalledWith("task-2")
  })

  it("keeps the blocked submit button focusable", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))

    expect(submitButton()).not.toBeDisabled()
    expect(submitButton()).toHaveAttribute("aria-disabled", "true")
  })
})

describe("ExerciseBlock try again", () => {
  it("returns to answering with the submitted answers still counted", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })

    const submission = makeStoredSubmission("sub-1", "task-1", { a: 1 })
    const submissionResult = {
      exercise_status: { score_given: 1, reviewing_stage: "NotStarted" },
      exercise_task_submission_results: [
        {
          submission,
          grading: null,
          model_solution_spec: null,
          exercise_task_exercise_service_slug: "survey",
        },
      ],
      user_course_instance_exercise_service_variables: [],
    } as unknown as StudentExerciseSlideSubmissionResult
    mockPostSubmission.mockResolvedValue(submissionResult)
    mockFetchExercise.mockResolvedValue(
      makeExercise([makeTask("task-1", 0, submission)], {
        exercise_slide_submission_counts: { "slide-1": 1 },
      }),
    )

    fireEvent.click(submitButton())
    const tryAgain = await screen.findByRole("button", { name: "try-again" })
    expect(iframeOf("task-1").postThisStateToIFrame.view_type).toBe("view-submission")
    // Some services' submission views never message the parent.
    expect(iframeOf("task-1").detectLoadFailure).toBe(false)

    fireEvent.click(tryAgain)

    await waitFor(() =>
      expect(iframeOf("task-1").postThisStateToIFrame.view_type).toBe("answer-exercise"),
    )
    expect(iframeOf("task-1").postThisStateToIFrame.data).toMatchObject({
      previous_submission: { a: 1 },
    })
    expectSubmittable()
  })

  it("opens the answer view from a freshly fetched exercise, whose file links have not expired", async () => {
    await renderExerciseBlock(
      makeExercise([
        makeTask("task-1", 0, makeStoredSubmission("sub-1", "task-1", { a: "cached" })),
      ]),
    )
    const tryAgain = await screen.findByRole("button", { name: "try-again" })
    mockFetchExercise.mockResolvedValue(
      makeExercise([
        makeTask("task-1", 0, makeStoredSubmission("sub-1", "task-1", { a: "fresh" })),
      ]),
    )

    fireEvent.click(tryAgain)

    await waitFor(() =>
      expect(iframeOf("task-1").postThisStateToIFrame.view_type).toBe("answer-exercise"),
    )
    expect(iframeOf("task-1").postThisStateToIFrame.data).toMatchObject({
      previous_submission: { a: "fresh" },
    })
  })

  it("keeps Try again disabled until a pending grading arrives", async () => {
    const submission = makeStoredSubmission("sub-1", "task-1", { a: 1 })
    const pendingTask = {
      ...makeTask("task-1", 0, submission),
      previous_submission_grading: { id: "grading-1", grading_progress: "Pending" },
    } as unknown as CourseMaterialExerciseTask
    await renderExerciseBlock(makeExercise([pendingTask]))
    const tryAgain = await screen.findByRole("button", { name: "try-again" })
    expect(tryAgain).toBeDisabled()

    const refetch = createDeferred<CourseMaterialExercise>()
    mockFetchExercise.mockReturnValueOnce(refetch.promise)
    await act(async () => {
      void queryClient.refetchQueries({ queryKey: ["exercise", EXERCISE_ID] })
      await flushQueryNotifications()
    })
    await act(async () => {
      refetch.resolve(
        makeExercise([
          {
            ...pendingTask,
            previous_submission_grading: { id: "grading-1", grading_progress: "FullyGraded" },
          } as unknown as CourseMaterialExerciseTask,
        ]),
      )
      await flushQueryNotifications()
    })
    await waitFor(() => expect(screen.getByRole("button", { name: "try-again" })).toBeEnabled())
  })
})

describe("ExerciseBlock iframe failure reporting", () => {
  const SECRET_ANSWER = "secret-answer-text"

  it("sends exactly one event with the load context and no answer data", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: SECRET_ANSWER }, valid: true })

    reportConnection("task-1", "loading")
    reportConnection("task-1", "failed", {
      stage: "document-loaded",
      elapsedMs: 10000,
      reloadCount: 1,
    })

    const reports = sentFailureReports()
    expect(reports).toHaveLength(1)
    expect(reports[0]).toMatchObject({
      error_source: "frontend",
      message: "Exercise iframe failed to load (survey)",
      details: {
        kind: "exercise-iframe-failure",
        failure: "load-failed",
        exercise_service_slug: "survey",
        iframe_origin: "https://plugin.example",
        view_type: "answer-exercise",
        stage: "document-loaded",
        elapsed_ms: 10000,
        reload_count: 1,
        user_agent: navigator.userAgent,
        course_id: "course-1",
        page_id: "page-1",
        exam_id: null,
        exercise_task_id: "task-1",
      },
    })
    const body = mockFetch.mock.calls[0]![1].body as string // safe: one call asserted above
    expect(body).not.toContain(SECRET_ANSWER)
    expect(body).not.toContain("public_spec")
  })

  it("sends nothing for an iframe that connects", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    reportConnection("task-1", "loading")
    reportConnection("task-1", "connected", { elapsedMs: 800 })
    reportConnection("task-1", "loading", { reloadCount: 1 })
    reportConnection("task-1", "connected", { reloadCount: 1 })

    expect(mockFetch).not.toHaveBeenCalled()
  })

  it("does not duplicate the event across reloads and re-renders", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    reportConnection("task-1", "failed", { elapsedMs: 10000 })
    reportConnection("task-1", "loading", { reloadCount: 1 })
    reportConnection("task-1", "failed", {
      stage: "document-loaded",
      elapsedMs: 10000,
      reloadCount: 1,
    })

    mockFetchExercise.mockResolvedValue(
      makeExercise([makeTask("task-1", 0)], {
        exercise: { ...makeExercise([]).exercise, name: "Renamed" },
      }),
    )
    await refetchQueries()
    reportConnection("task-1", "failed", { elapsedMs: 10000, reloadCount: 2 })

    expect(mockFetchExercise).toHaveBeenCalledTimes(2)
    expect(sentFailureReports()).toHaveLength(1)
  })

  it("reports again once the task points to another url", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    reportConnection("task-1", "failed", { elapsedMs: 10000 })

    mockFetchExercise.mockResolvedValue(
      makeExercise([
        { ...makeTask("task-1", 0), exercise_iframe_url: "https://other.example/iframe" },
      ]),
    )
    await refetchQueries()
    reportConnection("task-1", "failed", { elapsedMs: 10000 })

    expect(sentFailureReports().map((report) => report.details.iframe_origin)).toEqual([
      "https://plugin.example",
      "https://other.example",
    ])
  })

  it("reports a plugin's reload request once, with the last connection state", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    reportConnection("task-1", "connected", { stage: "port-sent", elapsedMs: 900 })
    act(() => {
      iframeOf("task-1").onReloadRequested?.()
      iframeOf("task-1").onReloadRequested?.()
    })

    const reports = sentFailureReports()
    expect(reports).toHaveLength(1)
    expect(reports[0]).toMatchObject({
      message: "Exercise iframe requested a reload (survey)",
      details: { failure: "reload-requested", stage: "port-sent", elapsed_ms: 900 },
    })
  })
})

const lockedChapterExercise = () =>
  makeExercise([makeTask("task-1", 0)], {
    exercise: {
      ...makeExercise([]).exercise,
      chapter_id: "chapter-2",
    },
  })

// A closed chapter renders no iframes, so `renderExerciseBlock` would wait for them in vain.
const renderLocked = () => {
  mockFetchExercise.mockResolvedValue(lockedChapterExercise())
  render(<ExerciseBlockUnderTest />)
}

const lockStatus = (status: string, lockedByTeacher: boolean) => ({
  chapter_id: "chapter-2",
  status,
  locked_by_teacher: lockedByTeacher,
})

describe("ExerciseBlock in a closed chapter", () => {
  it("says what opens a chapter that opens by points", async () => {
    mockCourse.chapter_locking_enabled = true
    mockCourse.chapters_open_by_points = true
    mockFetchLocks.mockResolvedValue([lockStatus("not_unlocked_yet", false)])
    renderLocked()

    expect(await screen.findByText("chapter-not-open-yet-get-points")).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "submit-button" })).not.toBeInTheDocument()
  })

  it("keeps the lock-to-continue wording when chapters are marked as done", async () => {
    mockCourse.chapter_locking_enabled = true
    mockFetchLocks.mockResolvedValue([lockStatus("not_unlocked_yet", false)])
    renderLocked()

    expect(await screen.findByText("chapter-locked-complete-previous")).toBeInTheDocument()
  })

  it("says the teacher closed the chapter", async () => {
    mockCourse.chapter_locking_enabled = true
    mockCourse.chapters_open_by_points = true
    mockFetchLocks.mockResolvedValue([lockStatus("completed_and_locked", true)])
    renderLocked()

    expect(await screen.findByText("chapter-closed-by-teacher")).toBeInTheDocument()
  })
})

describe("ExerciseBlock of an external tool", () => {
  afterEach(() => {
    mockLtiIsOn = true
  })

  it("says only that it cannot be shown while LTI is off", async () => {
    mockLtiIsOn = false
    mockFetchExercise.mockResolvedValue(makeLtiExercise())
    render(<ExerciseBlockUnderTest />)

    expect(await screen.findByText("dont-know-how-to-render-this-assignment")).toBeInTheDocument()
    expect(screen.queryByText(`tool of ${EXERCISE_ID}`)).not.toBeInTheDocument()
    expect(screen.queryByText("exercise-points-wait-for-tool")).not.toBeInTheDocument()
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
    expect(mockIframeProps.size).toBe(0)
  })

  it("asks to wait for the points and offers nothing to submit", async () => {
    mockFetchExercise.mockResolvedValue(makeLtiExercise())
    render(<ExerciseBlockUnderTest />)

    expect(await screen.findByText("exercise-points-wait-for-tool")).toBeInTheDocument()
    expect(screen.getByText(`tool of ${EXERCISE_ID}`)).toBeInTheDocument()
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
    expect(screen.queryByText("no-submission-received-for-this-exercise")).not.toBeInTheDocument()
    expect(screen.queryByText("dont-know-how-to-render-this-assignment")).not.toBeInTheDocument()
    expect(mockIframeProps.size).toBe(0)
  })

  it("shows the tool's comment as text and no way to try again", async () => {
    mockFetchExercise.mockResolvedValue(
      makeLtiExercise({
        previous_submission: makeStoredSubmission("submission-1", "task-1", {}),
        previous_submission_grading: {
          grading_progress: "FullyGraded",
          feedback_text: "<b>Well done</b>",
        } as unknown as NonNullable<CourseMaterialExerciseTask["previous_submission_grading"]>,
      }),
    )
    render(<ExerciseBlockUnderTest />)

    expect(await screen.findByText("<b>Well done</b>")).toBeInTheDocument()
    expect(screen.getByText(`tool of ${EXERCISE_ID}`)).toBeInTheDocument()
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
    expect(screen.queryByText("exercise-points-wait-for-tool")).not.toBeInTheDocument()
    expect(mockIframeProps.size).toBe(0)
  })
})

describe("ExerciseBlock after grading", () => {
  it("refetches the course progress, which can have opened chapters", async () => {
    const progressKey = [{ _id: "getCourseMaterialUserCourseProgress" }]
    queryClient.setQueryData(progressKey, [])
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    const submission = makeStoredSubmission("sub-1", "task-1", { a: 1 })
    mockPostSubmission.mockResolvedValue({
      exercise_status: { score_given: 1, reviewing_stage: "NotStarted" },
      exercise_task_submission_results: [
        {
          submission,
          grading: null,
          model_solution_spec: null,
          exercise_task_exercise_service_slug: "survey",
        },
      ],
      user_course_instance_exercise_service_variables: [],
    } as unknown as StudentExerciseSlideSubmissionResult)
    mockFetchExercise.mockResolvedValue(makeExercise([makeTask("task-1", 0, submission)]))
    expect(queryClient.getQueryState(progressKey)?.isInvalidated).toBe(false)

    fireEvent.click(submitButton())

    await waitFor(() => expect(queryClient.getQueryState(progressKey)?.isInvalidated).toBe(true))
  })
})

/** Sends `message` from the task's iframe and returns what the host answered on the port. */
const sendFromIframe = async (taskId: string, message: object): Promise<unknown> => {
  const postMessage = jest.fn()
  await act(async () => {
    await iframeOf(taskId).onMessageFromIframe(message, { postMessage } as unknown as MessagePort)
  })
  return postMessage.mock.calls[0]?.[0]
}

const PASTE_LINK = {
  paste_url: "http://project-331.local/shared-submissions/share-1",
  share_id: "share-1",
}

describe("ExerciseBlock pastes", () => {
  it("pastes the slide's latest answers, invalid ones and files included, and replies with the link", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0), makeTask("task-2", 1)]))
    reportConnection("task-1", "connected")
    await act(async () => {
      await iframeOf("task-1").onMessageFromIframe(
        { message: "current-state", data: null, files: ["upload-1"], valid: false },
        {} as unknown as MessagePort,
      )
    })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    mockPostAnswerPaste.mockResolvedValue(PASTE_LINK)

    const reply = await sendFromIframe("task-1", { message: "create-paste", requestId: "r-1" })

    expect(mockPostAnswerPaste).toHaveBeenCalledWith({
      path: { exercise_id: EXERCISE_ID },
      body: {
        exercise_slide_id: "slide-1",
        exercise_task_submissions: [
          {
            exercise_task_id: "task-1",
            answer_kind: "file",
            data_json: null,
            data_files: ["upload-1"],
          },
          { exercise_task_id: "task-2", answer_kind: "json", data_json: { b: 2 } },
        ],
      },
      // jsdom is not a secure context, so no proof is sent.
      headers: {},
    })
    expect(reply).toEqual({
      message: "paste-result",
      requestId: "r-1",
      success: true,
      url: PASTE_LINK.paste_url,
      pasteId: PASTE_LINK.share_id,
    })
  })

  it("shares the submission on screen rather than copying it", async () => {
    await renderExerciseBlock(withSubmission("submission-1"))
    mockPostSubmissionShare.mockResolvedValue(PASTE_LINK)

    const reply = await sendFromIframe("task-1", { message: "create-paste", requestId: "r-1" })

    expect(mockPostAnswerPaste).not.toHaveBeenCalled()
    expect(mockPostSubmissionShare).toHaveBeenCalledWith({
      path: {
        exercise_id: EXERCISE_ID,
        exercise_slide_submission_id: "slide-submission-of-submission-1",
      },
    })
    expect(reply).toMatchObject({ success: true, pasteId: PASTE_LINK.share_id })
  })

  it("shares the submission the refetch put on screen, not the one this tab sent", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    mockPostSubmission.mockResolvedValue({
      exercise_status: { score_given: 0, reviewing_stage: "NotStarted" },
      exercise_task_submission_results: [
        {
          submission: makeStoredSubmission("sent-here", "task-1", { a: 1 }),
          grading: null,
          model_solution_spec: null,
          exercise_task_exercise_service_slug: "survey",
        },
      ],
      user_course_instance_exercise_service_variables: [],
    } as unknown as StudentExerciseSlideSubmissionResult)
    const otherTabsExercise = makeExercise([
      makeTask("task-1", 0, makeStoredSubmission("sent-elsewhere", "task-1", { a: 2 })),
    ])
    mockFetchExercise.mockResolvedValue(otherTabsExercise)
    fireEvent.click(submitButton())
    await waitFor(() =>
      expect(iframeOf("task-1").postThisStateToIFrame).toMatchObject({
        view_type: "view-submission",
        data: { user_answer: { a: 2 } },
      }),
    )
    mockPostSubmissionShare.mockResolvedValue(PASTE_LINK)

    await sendFromIframe("task-1", { message: "create-paste", requestId: "r-1" })

    expect(mockPostSubmissionShare).toHaveBeenCalledWith({
      path: {
        exercise_id: EXERCISE_ID,
        exercise_slide_submission_id: "slide-submission-of-sent-elsewhere",
      },
    })
  })

  it("refuses a paste it did not offer, without asking the server", async () => {
    mockFetchExercise.mockResolvedValue(makeExercise([makeTask("task-1", 0)]))
    render(<ExerciseBlockUnderTest signedIn={false} />)
    await waitFor(() => expect(mockIframeProps.get("task-1")).toBeDefined())

    const reply = await sendFromIframe("task-1", { message: "create-paste", requestId: "r-1" })

    expect(mockPostAnswerPaste).not.toHaveBeenCalled()
    expect(reply).toEqual({
      message: "paste-result",
      requestId: "r-1",
      success: false,
      error: "paste-not-available",
    })
  })

  it("passes on a refusal in the student's language with when to try again", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    mockPostAnswerPaste.mockRejectedValue(
      new AppApiError({
        kind: "api",
        status: 429,
        messageKey: "paste_rate_limited",
        retryAfterSeconds: 30,
        userMessage: "Too many pastes of this exercise; try again later.",
      }),
    )

    const reply = (await sendFromIframe("task-1", {
      message: "create-paste",
      requestId: "r-1",
    })) as { success: boolean; error: string; retryAfterSeconds?: number }

    expect(reply.success).toBe(false)
    expect(reply.error).toContain("paste_rate_limited")
    expect(reply.error).not.toContain("try again later")
    expect(reply.retryAfterSeconds).toBe(30)
  })

  it("removes a link it made when the iframe asks", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    mockRevokeSubmissionShare.mockResolvedValue(true)

    const reply = await sendFromIframe("task-1", {
      message: "remove-paste",
      requestId: "r-2",
      pasteId: "share-1",
    })

    expect(mockRevokeSubmissionShare).toHaveBeenCalledWith({ path: { token: "share-1" } })
    expect(reply).toEqual({ message: "remove-paste-result", requestId: "r-2", success: true })
  })
})

/** The `prepare-answer` requests the host posted to the task's iframe. */
const prepareRequests = (taskId: string) =>
  mockPostToIframe.mock.calls
    .filter(
      ([id, message]) =>
        id === taskId && (message as { message?: string }).message === "prepare-answer",
    )
    .map(([, message]) => message as { requestId: string })

/** Answers the task's latest `prepare-answer` as an iframe would: its prepared answer, then the reply. */
const finishPreparing = async (
  taskId: string,
  outcome: { answer: { data: unknown; files?: string[] } } | { error: string },
) => {
  const request = prepareRequests(taskId).at(-1)
  if (!request) {
    throw new Error(`No prepare-answer was posted to ${taskId}`)
  }
  await act(async () => {
    const port = { postMessage: jest.fn() } as unknown as MessagePort
    if ("answer" in outcome) {
      await iframeOf(taskId).onMessageFromIframe(
        { message: "current-state", valid: true, ...outcome.answer },
        port,
      )
    }
    await iframeOf(taskId).onMessageFromIframe(
      "answer" in outcome
        ? { message: "answer-prepared", requestId: request.requestId, success: true }
        : {
            message: "answer-prepared",
            requestId: request.requestId,
            success: false,
            error: outcome.error,
          },
      port,
    )
  })
}

const UPLOAD = { message: "file-upload", requestId: "u-1", files: [new File(["x"], "a.tar")] }

describe("ExerciseBlock answer preparation", () => {
  it("prepares only the tasks whose service asks for it, and submits what they prepared", async () => {
    await renderExerciseBlock(
      makeExercise([makeTask("task-1", 0, null, true), makeTask("task-2", 1)]),
    )
    await reportAnswer("task-1", { data: null, valid: true })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })
    mockPostSubmission.mockReturnValue(new Promise(() => {}))

    fireEvent.click(submitButton())

    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    expect(prepareRequests("task-2")).toEqual([])
    expect(mockPostSubmission).not.toHaveBeenCalled()

    await finishPreparing("task-1", { answer: { data: null, files: ["upload-1"] } })

    await waitFor(() =>
      expect(mockPostSubmission).toHaveBeenCalledWith(
        expect.objectContaining({
          body: {
            exercise_slide_id: "slide-1",
            exercise_task_submissions: [
              {
                exercise_task_id: "task-1",
                answer_kind: "file",
                data_json: null,
                data_files: ["upload-1"],
              },
              { exercise_task_id: "task-2", answer_kind: "json", data_json: { b: 2 } },
            ],
          },
        }),
      ),
    )
  })

  it("submits without asking when no task's service prepares answers", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0)]))
    await reportAnswer("task-1", { data: { a: 1 }, valid: true })
    mockPostSubmission.mockReturnValue(new Promise(() => {}))

    fireEvent.click(submitButton())

    await waitFor(() => expect(mockPostSubmission).toHaveBeenCalled())
    expect(prepareRequests("task-1")).toEqual([])
  })

  it("submits nothing when preparing fails", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })

    fireEvent.click(submitButton())
    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    await finishPreparing("task-1", { error: "Upload failed" })

    await waitFor(() => expect(submitButton()).toHaveAttribute("aria-disabled", "false"))
    expect(mockPostSubmission).not.toHaveBeenCalled()
  })

  it("submits nothing when the iframe that must prepare is not connected", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })
    mockPostToIframe.mockReturnValue(false)

    fireEvent.click(submitButton())

    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    await act(flushQueryNotifications)
    expect(mockPostSubmission).not.toHaveBeenCalled()
  })

  it("refuses an answer upload outside a preparation, without storing anything", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })

    const reply = await sendFromIframe("task-1", UPLOAD)

    expect(reply).toMatchObject({ message: "upload-result", requestId: "u-1", success: false })
    expect(mockUploadFiles).not.toHaveBeenCalled()
  })

  it("accepts one answer upload per preparation", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })
    mockPostSubmission.mockReturnValue(new Promise(() => {}))
    fireEvent.click(submitButton())
    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))

    const first = await sendFromIframe("task-1", UPLOAD)
    const second = await sendFromIframe("task-1", { ...UPLOAD, requestId: "u-2" })

    expect(first).toMatchObject({ requestId: "u-1", success: true })
    expect(second).toMatchObject({ requestId: "u-2", success: false })
    expect(mockUploadFiles).toHaveBeenCalledTimes(1)
  })

  it("submits nothing when another task's answer became invalid while one prepared", async () => {
    await renderExerciseBlock(
      makeExercise([makeTask("task-1", 0, null, true), makeTask("task-2", 1)]),
    )
    await reportAnswer("task-1", { data: null, valid: true })
    await reportAnswer("task-2", { data: { b: 2 }, valid: true })

    fireEvent.click(submitButton())
    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    await reportAnswer("task-2", { data: null, valid: false, validityMessages: ["Pick one"] })
    await finishPreparing("task-1", { answer: { data: null, files: ["upload-1"] } })

    await act(flushQueryNotifications)
    expect(mockPostSubmission).not.toHaveBeenCalled()
  })

  it("submits the prepared answer, not one the iframe posted after replying", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })
    mockPostSubmission.mockReturnValue(new Promise(() => {}))
    fireEvent.click(submitButton())
    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    const requestId = prepareRequests("task-1")[0]?.requestId
    const port = { postMessage: jest.fn() } as unknown as MessagePort

    await act(async () => {
      const iframe = iframeOf("task-1")
      await iframe.onMessageFromIframe(
        { message: "current-state", data: null, files: ["upload-1"], valid: true },
        port,
      )
      await iframe.onMessageFromIframe(
        { message: "answer-prepared", requestId, success: true },
        port,
      )
      // Before the submit resumes: an edit the student made after the upload.
      void iframe.onMessageFromIframe({ message: "current-state", data: null, valid: true }, port)
    })

    await waitFor(() =>
      expect(mockPostSubmission).toHaveBeenCalledWith(
        expect.objectContaining({
          body: expect.objectContaining({
            exercise_task_submissions: [expect.objectContaining({ data_files: ["upload-1"] })],
          }),
        }),
      ),
    )
  })

  it("fails a prepare at once when the iframe reloads", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: true })

    fireEvent.click(submitButton())
    await waitFor(() => expect(prepareRequests("task-1")).toHaveLength(1))
    reportConnection("task-1", "loading")

    await waitFor(() => expect(submitButton()).toHaveAttribute("aria-disabled", "false"))
    expect(mockPostSubmission).not.toHaveBeenCalled()
    const reply = await sendFromIframe("task-1", UPLOAD)
    expect(reply).toMatchObject({ success: false })
  })

  it("sends one prepare for two pastes asked at once", async () => {
    await renderExerciseBlock(makeExercise([makeTask("task-1", 0, null, true)]))
    await reportAnswer("task-1", { data: null, valid: false })
    const port = { postMessage: jest.fn() } as unknown as MessagePort
    const iframe = iframeOf("task-1")
    let pastes: Promise<unknown> = Promise.resolve()
    await act(async () => {
      pastes = Promise.all([
        iframe.onMessageFromIframe({ message: "create-paste", requestId: "r-1" }, port),
        iframe.onMessageFromIframe({ message: "create-paste", requestId: "r-2" }, port),
      ])
      await flushQueryNotifications()
    })
    expect(prepareRequests("task-1")).toHaveLength(1)

    await finishPreparing("task-1", { error: "Upload failed" })
    await act(() => pastes)
    expect(jest.mocked(port.postMessage).mock.calls.map(([reply]) => reply)).toEqual([
      expect.objectContaining({ requestId: "r-1", success: false, error: "Upload failed" }),
      expect.objectContaining({ requestId: "r-2", success: false, error: "Upload failed" }),
    ])
  })

  it("prepares the answer before pasting it, and uploads for a paste after the deadline", async () => {
    await renderExerciseBlock(
      makeExercise([makeTask("task-1", 0, null, true)], {
        exercise: { ...makeExercise([]).exercise, deadline: "2020-01-01T00:00:00Z" },
      } as Partial<CourseMaterialExercise>),
    )
    await reportAnswer("task-1", { data: null, valid: false })
    mockPostAnswerPaste.mockResolvedValue(PASTE_LINK)

    const port = { postMessage: jest.fn() } as unknown as MessagePort
    let paste: Promise<unknown> = Promise.resolve()
    // Not an act() left open until the reply: the ones inside it would stop later tests rendering.
    await act(async () => {
      paste = Promise.resolve(
        iframeOf("task-1").onMessageFromIframe({ message: "create-paste", requestId: "r-1" }, port),
      )
      await flushQueryNotifications()
    })
    expect(prepareRequests("task-1")).toHaveLength(1)
    expect(mockPostAnswerPaste).not.toHaveBeenCalled()
    await sendFromIframe("task-1", UPLOAD)
    await finishPreparing("task-1", { answer: { data: null, files: ["upload-1"] } })

    expect(mockUploadFiles).toHaveBeenCalledWith("task-1", UPLOAD.files, true, null)
    await act(() => paste)
    expect(port.postMessage).toHaveBeenCalledWith(
      expect.objectContaining({ message: "paste-result", success: true }),
    )
    expect(mockPostAnswerPaste).toHaveBeenCalledWith(
      expect.objectContaining({
        body: expect.objectContaining({
          exercise_task_submissions: [
            expect.objectContaining({ exercise_task_id: "task-1", data_files: ["upload-1"] }),
          ],
        }),
      }),
    )
  })
})
