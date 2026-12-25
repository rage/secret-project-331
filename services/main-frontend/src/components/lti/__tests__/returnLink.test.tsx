"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen } from "@testing-library/react"
import { createStore, Provider } from "jotai"
import { useState } from "react"

import { useQuickActionsItems } from "@/components/Topbar/hooks/useQuickActionsItems"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import ExamReturnLink from "../exam/ExamReturnLink"
import { ltiReturnLinkAtom } from "../returnLink"

let mockExamData: unknown = null
let mockLtiIsOn = true
jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: mockLtiIsOn, isLoading: false }),
}))
jest.mock("@/state/course-material", () => {
  // jest.mock factories can't use the file's imports.
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const { atom }: typeof import("jotai") = require("jotai")
  return { courseMaterialAtom: atom(() => ({ examData: mockExamData })) }
})
jest.mock("@/state/course-material/selectors", () => {
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const { atom }: typeof import("jotai") = require("jotai")
  return { currentCourseIdAtom: atom(null), currentPageIdAtom: atom(null) }
})
jest.mock("@/shared-module/common/hooks/useAuthorizeMultiple", () => ({
  __esModule: true,
  default: () => ({ isSuccess: false }),
}))

const RETURN_LINK = { platform_name: "Mock Moodle", url: "https://moodle.example/back" }

/** `undefined` while the page does not know. */
type SignedIn = boolean | undefined

const storeWithLink = (isSignedIn = true) => {
  const store = createStore()
  store.set(ltiReturnLinkAtom, { ...RETURN_LINK, is_signed_in: isSignedIn })
  return store
}

const stored = () => JSON.parse(window.sessionStorage.getItem("lti-return-link") ?? "null")

let changeSignedIn: (signedIn: SignedIn) => void

const Site: React.FC<React.PropsWithChildren<{ first: SignedIn }>> = ({ first, children }) => {
  const [signedIn, setSignedIn] = useState(first)
  changeSignedIn = (next) => act(() => setSignedIn(next))
  return (
    <LoginStateContext.Provider
      value={{ isLoading: false, refresh: () => Promise.resolve(), signedIn }}
    >
      {children}
    </LoginStateContext.Provider>
  )
}

/** Without `store`, the page is as after a reload: only the tab's own storage is left. */
const renderFor = (signedIn: SignedIn, content: React.ReactNode, store = createStore()) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Provider store={store}>
        <Site first={signedIn}>{content}</Site>
      </Provider>
    </QueryClientProvider>,
  )

const Menu: React.FC = () =>
  useQuickActionsItems().items.map((item) => (
    <a key={item.id} href={item.href}>
      {item.label}
    </a>
  ))

const renderExamLink = (examData: unknown) => {
  mockExamData = examData
  return renderFor(true, <ExamReturnLink />, storeWithLink())
}

const link = () => screen.queryByRole("link", { name: "signup-back-to-platform" })

beforeEach(() => window.sessionStorage.clear())
afterEach(() => jest.useRealTimers())

describe("The link back to the platform", () => {
  it("is in the top bar menu", () => {
    storeWithLink()
    renderFor(true, <Menu />)
    expect(link()).toHaveAttribute("href", RETURN_LINK.url)
  })

  it("is not there while LTI is off", () => {
    mockLtiIsOn = false
    storeWithLink()
    renderFor(true, <Menu />)
    mockLtiIsOn = true
    expect(link()).toBeNull()
  })

  it("is not there on any other visit", () => {
    renderFor(true, <Menu />)
    expect(link()).toBeNull()
  })

  it("is forgotten when the learner logs out", () => {
    renderFor(true, <Menu />, storeWithLink())
    expect(link()).toBeVisible()
    // As `useLogout` empties the query cache before it asks again.
    changeSignedIn(undefined)
    expect(link()).toBeNull()
    expect(stored()).toMatchObject(RETURN_LINK)
    changeSignedIn(false)
    expect(link()).toBeNull()
    expect(stored()).toBeNull()
  })

  it("is forgotten on a reload after a logout in another tab", () => {
    storeWithLink()
    renderFor(undefined, <Menu />)
    changeSignedIn(false)
    expect(stored()).toBeNull()
    changeSignedIn(true)
    expect(link()).toBeNull()
  })

  it("stays with a visitor who signs in, until they log out", () => {
    storeWithLink(false)
    renderFor(false, <Menu />)
    expect(link()).toBeVisible()
    changeSignedIn(true)
    expect(link()).toBeVisible()
    changeSignedIn(false)
    expect(link()).toBeNull()
    expect(stored()).toBeNull()
  })

  it("survives a reload of the tab but not a day", () => {
    jest.useFakeTimers({ now: new Date("2026-01-01T10:00:00Z") })
    storeWithLink(false)
    const { unmount } = renderFor(false, <Menu />)
    expect(link()).toBeVisible()
    unmount()
    jest.setSystemTime(new Date("2026-01-02T10:00:00Z"))
    renderFor(false, <Menu />)
    expect(link()).toBeNull()
  })

  it.each([
    ["the learner ended the exam", false, "StudentTimeUp"],
    ["the results are shown", false, "StudentCanViewGrading"],
    ["the exam closed", true, "EnrolledAndStarted"],
  ])("is on the exam page when %s", async (_case, ended, tag) => {
    renderExamLink({ ended, enrollment_data: { tag } })
    expect(await screen.findByRole("link", { name: "signup-back-to-platform" })).toHaveAttribute(
      "href",
      RETURN_LINK.url,
    )
  })

  it.each(["NotEnrolled", "NotYetStarted", "EnrolledAndStarted"])(
    "is not on the exam page before the end (%s)",
    (tag) => {
      renderExamLink({ ended: false, enrollment_data: { tag } })
      expect(screen.queryByRole("link")).toBeNull()
    },
  )
})
