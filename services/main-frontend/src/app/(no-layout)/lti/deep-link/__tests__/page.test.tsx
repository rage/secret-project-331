"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import { StrictMode } from "react"

import { openLtiPicker, openLtiPickerCourse, submitLtiPicker } from "@/generated/api/sdk.generated"
import type {
  LtiPickerCourseOpening,
  LtiPickerOpening,
  LtiPickerSubmission,
} from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import LtiDeepLinkPage from "../page"
import { connectToRelay, submitHere } from "../pickerRelay"

jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: true, isLoading: false }),
}))
jest.mock("next/navigation", () => ({
  useRouter: () => ({ replace: jest.fn() }),
  useSearchParams: () => new URLSearchParams("code=first"),
}))
jest.mock("@/shared-module/common/hooks/usePageTitle", () => ({ usePageTitle: () => {} }))
jest.mock("@/generated/api/sdk.generated", () => ({
  openLtiPicker: jest.fn(),
  openLtiPickerCourse: jest.fn(),
  submitLtiPicker: jest.fn(),
}))
jest.mock("@/app/not-found", () => ({ __esModule: true, default: () => null }))
jest.mock("../pickerRelay", () => ({ connectToRelay: jest.fn(), submitHere: jest.fn() }))

const mockOpen = openLtiPicker as unknown as jest.Mock<Promise<LtiPickerOpening>>
const mockOpenCourse = openLtiPickerCourse as unknown as jest.Mock<Promise<LtiPickerCourseOpening>>
const mockSubmit = submitLtiPicker as unknown as jest.Mock<Promise<LtiPickerSubmission>>
const mockConnect = connectToRelay as unknown as jest.Mock
const mockHandOver = jest.fn()
const mockIsReady = jest.fn()
const mockSubmitHere = submitHere as unknown as jest.Mock

const opened = (acceptsMultiple: boolean): Extract<LtiPickerOpening, { status: "opened" }> => ({
  status: "opened",
  platform_name: "Mock Moodle",
  accepts_multiple: acceptsMultiple,
  max_items: 200,
  from_frame: true,
  groups: [
    {
      kind: "exam",
      items: [
        { target: "exam:1", title: "Published exam", is_published: true },
        { target: "exam:2", title: "New exam", is_published: false },
      ],
    },
  ],
  courses: [
    {
      target: "course:1",
      title: "Course",
      versions: [
        { course_id: "en", title: "Course in English", language_code: "en-US" },
        { course_id: "fi", title: "Course in Finnish", language_code: "fi-FI" },
      ],
    },
    {
      target: "course:2",
      title: "Other course",
      versions: [{ course_id: "other", title: "Other course", language_code: "en-US" }],
    },
    {
      target: "course:3",
      title: "Second course",
      versions: [{ course_id: "second", title: "Second course", language_code: "en-US" }],
    },
  ],
})

const courseContent: LtiPickerCourseOpening = {
  status: "opened",
  content: {
    chapters: [
      {
        chapter_number: 1,
        title: "First",
        target: "chapter:1",
        exercises: [{ target: "exercise:1", title: "On the front page" }],
        pages: [
          {
            target: "page:1",
            title: "First page",
            exercises: [{ target: "exercise:2", title: "On the page" }],
          },
        ],
      },
      { chapter_number: 2, title: "Second", target: "chapter:2", exercises: [], pages: [] },
      { chapter_number: 3, title: "Third", target: null, exercises: [], pages: [] },
    ],
    pages: [{ target: "page:2", title: "Course front page", exercises: [] }],
  },
}

const secondCourseContent: LtiPickerCourseOpening = {
  status: "opened",
  content: {
    chapters: [
      { chapter_number: 1, title: "Ninth", target: "chapter:9", exercises: [], pages: [] },
    ],
    pages: [{ target: "page:9", title: "Another front page", exercises: [] }],
  },
}

function renderPage(signedIn = true) {
  render(
    <StrictMode>
      <QueryClientProvider client={new QueryClient()}>
        <LoginStateContext.Provider
          value={{ isLoading: false, refresh: () => Promise.resolve(), signedIn }}
        >
          <LtiDeepLinkPage />
        </LoginStateContext.Provider>
      </QueryClientProvider>
    </StrictMode>,
  )
}

beforeEach(() => {
  jest.resetAllMocks()
  mockIsReady.mockResolvedValue(true)
  mockConnect.mockReturnValue({
    isReady: mockIsReady,
    handOver: mockHandOver,
    disconnect: jest.fn(),
  })
  mockSubmit.mockResolvedValue({ status: "submitted", code: "choice", submit_path: "/submit" })
  jest.spyOn(window, "close").mockImplementation(() => {})
  window.history.replaceState(null, "", "/lti/deep-link?code=first")
})

const add = () => fireEvent.click(screen.getByRole("button", { name: "picker-add" }))

// The mocked `t` names every chapter alike, so they are found by their value.
const choice = (target: string) => {
  const input = document.querySelector<HTMLInputElement>(
    `input[name="checked.${target}"], input[value="${target}"]`,
  )
  if (!input) {
    throw new Error(`No choice for ${target}`)
  }
  return input
}
const chooseCourse = async (name: string) => {
  fireEvent.click(await screen.findByRole("button", { name: /picker-course/ }))
  fireEvent.click(within(screen.getByRole("listbox")).getByRole("option", { name }))
}
const expand = (name: string) => fireEvent.click(screen.getByRole("button", { name }))

/** Opens the course and waits for its content. */
const openIn = async (course: string) => {
  const calls = mockOpenCourse.mock.calls.length
  await chooseCourse(course)
  await waitFor(() => expect(mockOpenCourse).toHaveBeenCalledTimes(calls + 1))
  await screen.findByRole("button", { name: "picker-other-pages" })
}
const elsewhereNotice = () => screen.queryByText("picker-elsewhere-title")

// The global react-i18next mock returns translation keys.
describe("LTI picker page", () => {
  it("keeps the code for after the login without spending it", () => {
    renderPage(false)
    expect(screen.getByRole("link", { name: "link-sign-in-button" })).toHaveAttribute(
      "href",
      expect.stringContaining(encodeURIComponent("/lti/deep-link?code=first")),
    )
    expect(mockOpen).not.toHaveBeenCalled()
  })

  it("sends several items and publishes only the unpublished one", async () => {
    mockOpen.mockResolvedValue(opened(true))
    mockHandOver.mockResolvedValue("sent")
    renderPage()
    fireEvent.click(await screen.findByRole("checkbox", { name: "Published exam" }))
    fireEvent.click(screen.getByRole("checkbox", { name: "New exam" }))
    expect(screen.getAllByText("picker-not-published")).toHaveLength(1)
    add()
    expect(await screen.findByRole("heading", { name: "picker-done-title" })).toHaveFocus()
    expect(mockOpen).toHaveBeenCalledTimes(1)
    expect(mockSubmit).toHaveBeenCalledWith({
      body: {
        code: "first",
        items: [
          { target: "exam:1", may_publish: false },
          { target: "exam:2", may_publish: true },
        ],
      },
    })
    expect(mockHandOver).toHaveBeenCalledWith("choice")
    expect(window.close).toHaveBeenCalledTimes(1)
  })

  it("lets only one item be picked when the platform takes one", async () => {
    mockOpen.mockResolvedValue(opened(false))
    mockHandOver.mockResolvedValue("sent")
    renderPage()
    await screen.findByRole("radio", { name: "Published exam" })
    add()
    expect(await screen.findByRole("alert")).toHaveTextContent("picker-select-one")
    expect(mockSubmit).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole("radio", { name: /^New exam/ }))
    add()
    await waitFor(() =>
      expect(mockSubmit).toHaveBeenCalledWith({
        body: { code: "first", items: [{ target: "exam:2", may_publish: true }] },
      }),
    )
  })

  it("tells the platform that nothing was picked, and shows a lost platform", async () => {
    mockOpen.mockResolvedValue({ ...opened(true), groups: [], courses: [] })
    mockHandOver.mockResolvedValue("lost")
    renderPage()
    expect(await screen.findByText("picker-empty-title")).toBeVisible()
    fireEvent.click(screen.getByRole("button", { name: "picker-cancel" }))
    expect(await screen.findByRole("heading", { name: "picker-closed-title" })).toBeVisible()
    expect(mockSubmit).toHaveBeenCalledWith({ body: { code: "first", items: [] } })
    expect(window.close).not.toHaveBeenCalled()
    expect(screen.queryByText("picker-maybe-published")).toBeNull()
  })

  it("submits nothing when the relay does not answer", async () => {
    mockOpen.mockResolvedValue(opened(true))
    mockIsReady.mockResolvedValue(false)
    renderPage()
    fireEvent.click(await screen.findByRole("checkbox", { name: "New exam" }))
    add()
    expect(await screen.findByText("picker-unreachable-body")).toBeVisible()
    expect(mockSubmit).not.toHaveBeenCalled()
    expect(mockSubmitHere).not.toHaveBeenCalled()
    expect(screen.queryByText("picker-maybe-published")).toBeNull()
  })

  it("tells what may be published when the choice is lost", async () => {
    mockOpen.mockResolvedValue(opened(true))
    mockHandOver.mockResolvedValue("lost")
    renderPage()
    fireEvent.click(await screen.findByRole("checkbox", { name: "New exam" }))
    add()
    expect(await screen.findByRole("heading", { name: "picker-closed-title" })).toBeVisible()
    expect(screen.getByText("picker-maybe-published")).toBeVisible()
  })

  it("posts the choice itself when the platform opened it without a frame", async () => {
    mockOpen.mockResolvedValue({ ...opened(true), from_frame: false })
    renderPage()
    fireEvent.click(await screen.findByRole("checkbox", { name: "Published exam" }))
    add()
    await waitFor(() => expect(mockSubmitHere).toHaveBeenCalledWith("choice", "/submit"))
    expect(mockIsReady).not.toHaveBeenCalled()
    expect(mockHandOver).not.toHaveBeenCalled()
  })

  it("explains a refusal", async () => {
    mockOpen.mockResolvedValue({
      status: "refused",
      error_code: "launch_expired",
      problem: "expired",
      reference_id: "6b3c1f0e-8f3c-4f0e-9a51-0c6f3c1d2e4f",
    })
    renderPage()
    expect(await screen.findByText("link-error-expired")).toBeVisible()
    expect(screen.getByText("launch_expired")).toBeVisible()
  })

  it("does not offer the form again after a failed submit", async () => {
    mockOpen.mockResolvedValue(opened(true))
    mockSubmit.mockRejectedValue(new Error("failed"))
    renderPage()
    fireEvent.click(await screen.findByRole("checkbox", { name: "New exam" }))
    add()
    expect(await screen.findByRole("heading", { name: "picker-failed-title" })).toBeVisible()
    expect(screen.getByText("picker-maybe-published")).toBeVisible()
    expect(screen.queryByRole("button", { name: "picker-add" })).toBeNull()
    expect(mockHandOver).not.toHaveBeenCalled()
  })

  describe("courses", () => {
    it("picks from a course with the code that opening it returned", async () => {
      mockOpen.mockResolvedValue(opened(true))
      mockOpenCourse.mockResolvedValue(courseContent)
      mockHandOver.mockResolvedValue("sent")
      renderPage()
      await chooseCourse("Other course")
      await screen.findByText("picker-no-front-page")
      expect(mockOpenCourse).toHaveBeenCalledTimes(1)
      expect(mockOpenCourse).toHaveBeenCalledWith({ body: { code: "first", course_id: "other" } })

      fireEvent.click(screen.getByRole("button", { name: "picker-every-chapter" }))
      expect(screen.queryByText("picker-overlap-title")).toBeNull()
      expand("picker-chapter-content")
      fireEvent.click(choice("exercise:2"))
      expect(screen.getByText("picker-overlap-title")).toBeVisible()
      // The exercise stays chosen when it is not shown.
      expand("picker-chapter-content picker-chosen")
      add()
      await waitFor(() =>
        expect(mockSubmit).toHaveBeenCalledWith({
          body: {
            code: "first",
            items: ["chapter:1", "exercise:2", "chapter:2"].map((target) => ({
              target,
              may_publish: false,
              course_id: "other",
            })),
          },
        }),
      )
    })

    it("warns about a course picked with something in it", async () => {
      mockOpen.mockResolvedValue(opened(true))
      mockOpenCourse.mockResolvedValue(courseContent)
      renderPage()
      await chooseCourse("Other course")
      fireEvent.click(await screen.findByRole("checkbox", { name: "picker-whole-course" }))
      expect(screen.queryByText("picker-overlap-title")).toBeNull()
      expand("picker-other-pages")
      fireEvent.click(choice("page:2"))
      const warning = screen.getByText("picker-overlap-title")
      expect(warning).toBeVisible()
      expect(warning.closest('[role="status"]')).not.toBeNull()
    })

    it("lets only one item of a course be picked when the platform takes one", async () => {
      mockOpen.mockResolvedValue(opened(false))
      mockOpenCourse.mockResolvedValue(courseContent)
      mockHandOver.mockResolvedValue("sent")
      renderPage()
      fireEvent.click(await screen.findByRole("radio", { name: "Published exam" }))
      await chooseCourse("Other course")
      await screen.findByText("picker-no-front-page")
      expect(screen.queryByRole("button", { name: "picker-every-chapter" })).toBeNull()
      expand("picker-chapter-content")
      fireEvent.click(choice("page:1"))
      expect(screen.getByRole("radio", { name: "Published exam" })).not.toBeChecked()
      add()
      await waitFor(() =>
        expect(mockSubmit).toHaveBeenCalledWith({
          body: {
            code: "first",
            items: [{ target: "page:1", may_publish: false, course_id: "other" }],
          },
        }),
      )
    })

    describe("choices in a course that is no longer shown", () => {
      beforeEach(() => {
        mockOpenCourse.mockImplementation(((request: { body: { course_id: string } }) =>
          Promise.resolve(
            request.body.course_id === "other" ? courseContent : secondCourseContent,
          )) as never)
        mockHandOver.mockResolvedValue("sent")
      })

      it("are not added, and the teacher is told until they return to the course", async () => {
        mockOpen.mockResolvedValue(opened(true))
        renderPage()
        fireEvent.click(await screen.findByRole("checkbox", { name: "Published exam" }))
        await openIn("Other course")
        fireEvent.click(choice("chapter:1"))
        expect(elsewhereNotice()).toBeNull()

        await openIn("Second course")
        expect(elsewhereNotice()).toBeVisible()
        expect(elsewhereNotice()?.closest('[role="status"]')).not.toBeNull()
        await openIn("Other course")
        expect(elsewhereNotice()).toBeNull()
        expect(choice("chapter:1")).toBeChecked()

        await openIn("Second course")
        fireEvent.click(choice("chapter:9"))
        expect(elsewhereNotice()).toBeVisible()
        add()
        await waitFor(() =>
          expect(mockSubmit).toHaveBeenCalledWith({
            body: {
              code: "first",
              items: [
                { target: "exam:1", may_publish: false },
                { target: "chapter:9", may_publish: false, course_id: "second" },
              ],
            },
          }),
        )
      })

      it("say nothing when nothing is chosen there any more", async () => {
        mockOpen.mockResolvedValue(opened(true))
        renderPage()
        fireEvent.click(await screen.findByRole("checkbox", { name: "Published exam" }))
        await openIn("Other course")
        fireEvent.click(choice("chapter:1"))
        fireEvent.click(choice("chapter:1"))
        await openIn("Second course")
        expect(elsewhereNotice()).toBeNull()
      })

      it("are told about when the platform takes one item", async () => {
        mockOpen.mockResolvedValue(opened(false))
        renderPage()
        await openIn("Other course")
        fireEvent.click(choice("chapter:1"))
        expect(elsewhereNotice()).toBeNull()
        await openIn("Second course")
        expect(elsewhereNotice()).toBeVisible()
        add()
        expect(await screen.findByRole("alert")).toHaveTextContent("picker-select-one")
        expect(mockSubmit).not.toHaveBeenCalled()

        fireEvent.click(screen.getByRole("radio", { name: "Published exam" }))
        expect(elsewhereNotice()).toBeNull()
      })
    })

    it("asks to choose fewer when there are too many", async () => {
      mockOpen.mockResolvedValue({ ...opened(true), max_items: 2 })
      mockOpenCourse.mockResolvedValue(courseContent)
      mockHandOver.mockResolvedValue("sent")
      renderPage()
      fireEvent.click(await screen.findByRole("checkbox", { name: "Published exam" }))
      await chooseCourse("Other course")
      fireEvent.click(await screen.findByRole("button", { name: "picker-every-chapter" }))
      add()
      expect(await screen.findByRole("alert")).toHaveTextContent("picker-too-many")
      expect(mockSubmit).not.toHaveBeenCalled()

      fireEvent.click(screen.getByRole("checkbox", { name: "Published exam" }))
      add()
      await waitFor(() => expect(mockSubmit).toHaveBeenCalledTimes(1))
    })

    it("asks to start again when a course cannot be opened", async () => {
      mockOpen.mockResolvedValue(opened(true))
      mockOpenCourse.mockRejectedValue(new Error("failed"))
      renderPage()
      await chooseCourse("Other course")
      expect(
        await screen.findByRole("heading", { name: "picker-course-failed-title" }),
      ).toHaveFocus()
      expect(screen.queryByRole("button", { name: "picker-add" })).toBeNull()
    })
  })
})
