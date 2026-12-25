"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"
import { createStore, Provider } from "jotai"

import UnconnectedVisitNotice from "../course/UnconnectedVisitNotice"
import { ltiUnconnectedVisitAtom } from "../unconnectedVisit"

const COURSE = "/org/uh/courses/physics"

const mockPathname = jest.fn<string, []>()
jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: true, isLoading: false }),
}))
jest.mock("next/navigation", () => ({ usePathname: () => mockPathname() }))

const renderNotice = (visit: { can_connect: boolean } | null, pathname = `${COURSE}/chapter-1`) => {
  mockPathname.mockReturnValue(pathname)
  const store = createStore()
  store.set(
    ltiUnconnectedVisitAtom,
    visit && { platform_name: "Mock Moodle", course_path: COURSE, ...visit },
  )
  return render(
    <Provider store={store}>
      <UnconnectedVisitNotice />
    </Provider>,
  )
}

beforeEach(() => window.sessionStorage.clear())

// The global react-i18next mock returns translation keys.
describe("Course material read without an account", () => {
  it("says that no points are sent until the learner opens the platform's link again", () => {
    renderNotice({ can_connect: true })
    expect(screen.getByText("read-anonymous-title")).toBeVisible()
    expect(screen.getByText("read-reopen-body")).toBeVisible()
  })

  it("does not promise that opening it again helps when the platform named nobody", () => {
    renderNotice({ can_connect: false })
    expect(screen.getByText("read-anonymous-title")).toBeVisible()
    expect(screen.queryByText("read-reopen-body")).toBeNull()
  })

  it("shows nothing on any other visit", () => {
    expect(renderNotice(null).container).toBeEmptyDOMElement()
    const elsewhere = renderNotice({ can_connect: true }, `${COURSE}-2/chapter-1`)
    expect(elsewhere.container).toBeEmptyDOMElement()
  })
})
