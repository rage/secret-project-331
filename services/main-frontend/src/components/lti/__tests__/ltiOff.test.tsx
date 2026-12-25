"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen } from "@testing-library/react"
import { createStore, Provider } from "jotai"
import React, { useEffect } from "react"

import CourseOtherLayout from "@/app/(layout)/manage/courses/[id]/other/layout"
import CourseLtiPage from "@/app/(layout)/manage/courses/[id]/other/lti/page"
import ManageLtiLayout from "@/app/(layout)/manage/lti/layout"
import FrontPage from "@/app/(layout)/page"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import PublishedCourseMoveNotice from "../course/PublishedCourseMoveNotice"
import UnconnectedVisitNotice from "../course/UnconnectedVisitNotice"
import { withLtiEnabled } from "../LtiGate"
import { ltiUnconnectedVisitAtom } from "../unconnectedVisit"

const mockStatus = jest.fn()
let mockIsAdmin = false
const mockAuthorize = () => ({ isPending: false, isSuccess: true, data: [mockIsAdmin] })

jest.mock("@/generated/api/@tanstack/react-query.generated", () => {
  // oxlint-disable-next-line unicorn/consistent-function-scoping -- a mock factory is hoisted
  const answering = (key: string, data: unknown) => () => ({
    queryKey: [key],
    queryFn: () => Promise.resolve(data),
  })
  return {
    getLtiStatusOptions: () => ({ queryKey: ["status"], queryFn: () => mockStatus() }),
    getLtiAdminSettingsOptions: answering("settings", { tools_enabled: true }),
    getCourseLtiPublicationsOptions: answering("publications", { platforms: [] }),
    getAgentChangesetCountsOptions: answering("changesets", { has_changesets: false }),
  }
})
jest.mock("@/shared-module/common/hooks/useAuthorizeMultiple", () => ({
  __esModule: true,
  default: () => mockAuthorize(),
}))
jest.mock("@/shared-module/common/components/OnlyRenderIfPermissions", () => ({
  __esModule: true,
  default: ({ children }: React.PropsWithChildren) => (mockIsAdmin ? children : null),
}))
jest.mock("next/navigation", () => ({
  useParams: () => ({ id: "course-1" }),
  usePathname: () => "/org/uh/courses/physics/chapter-1",
  useRouter: () => ({ replace: jest.fn() }),
}))
jest.mock("@/app/(layout)/MyCourses", () => ({ __esModule: true, default: () => null }))
jest.mock("@/components/lti/course/CourseLtiSection", () => ({
  __esModule: true,
  default: () => "course section",
}))
jest.mock("@/components/breadcrumbs/useRegisterBreadcrumbs", () => ({
  useRegisterBreadcrumbs: jest.fn(),
}))
jest.mock("@/hooks/useCourseQuery", () => ({ useCourseQuery: () => ({ data: undefined }) }))
jest.mock("@/hooks/count/useFlaggedSuspectedCheaterCount", () => ({
  __esModule: true,
  default: () => () => ({ data: 0 }),
}))
jest.mock("@/hooks/count/useOpenAgentChangeCount", () => ({
  __esModule: true,
  default: () => () => ({ data: 0 }),
}))
jest.mock("@/components/Navigation/RouteTabList/RouteTabPageTitle", () => ({
  RouteTabPageTitle: () => null,
}))
jest.mock("@/components/Navigation/RouteTabList/RouteTabList", () => ({
  RouteTabList: ({ tabs }: { tabs: { title: string }[] }) => tabs.map(({ title }) => title).join(),
}))

const ON = () => Promise.resolve({ enabled: true })
const OFF = () => Promise.resolve({ enabled: false })
const FAILED = () => Promise.reject(new Error("Service unavailable"))
const LOADING = () => new Promise(() => {})

const queryClient = () => new QueryClient({ defaultOptions: { queries: { retry: false } } })

const show = async (
  answer: () => Promise<unknown>,
  content: React.ReactNode,
  { client = queryClient(), store = createStore() } = {},
) => {
  mockStatus.mockImplementation(answer)
  const view = render(
    <QueryClientProvider client={client}>
      <Provider store={store}>
        <LoginStateContext.Provider
          value={{ isLoading: false, refresh: jest.fn(), signedIn: true }}
        >
          {content}
        </LoginStateContext.Provider>
      </Provider>
    </QueryClientProvider>,
  )
  await act(async () => {
    await new Promise((resolve) => {
      setTimeout(resolve, 20)
    })
  })
  return view
}

const notFound = () => screen.queryByRole("heading", { name: "not-found-title" })

beforeEach(() => {
  mockIsAdmin = false
  window.sessionStorage.clear()
})

describe("The front page", () => {
  it.each([
    { who: "an admin", isAdmin: true, answer: ON, links: 1 },
    { who: "an admin while it is off", isAdmin: true, answer: OFF, links: 0 },
    { who: "an admin when the request fails", isAdmin: true, answer: FAILED, links: 0 },
    { who: "an admin before the answer", isAdmin: true, answer: LOADING, links: 0 },
    { who: "others", isAdmin: false, answer: ON, links: 0 },
  ])("links to LTI for $who: $links", async ({ isAdmin, answer, links }) => {
    mockIsAdmin = isAdmin
    await show(answer, <FrontPage />)
    expect(screen.queryAllByRole("link", { name: "nav-title" })).toHaveLength(links)
    expect(screen.getByRole("link", { name: "link-text-all-organizations" })).toBeVisible()
  })
})

describe("An LTI page", () => {
  const admin = <ManageLtiLayout>admin section</ManageLtiLayout>

  it("opens while LTI is on", async () => {
    mockIsAdmin = true
    await show(ON, admin)
    expect(screen.getByText(/admin section/)).toBeVisible()
    expect(notFound()).toBeNull()
  })

  it.each([OFF, FAILED])("is not found for an admin while LTI is off", async (answer) => {
    mockIsAdmin = true
    await show(answer, admin)
    expect(notFound()).toBeVisible()
    expect(screen.queryByText(/admin section|nav-tab-platforms/)).toBeNull()
  })

  it("is not found for a teacher of the course either", async () => {
    await show(ON, <CourseLtiPage />)
    expect(screen.getByText("course section")).toBeVisible()
    await show(OFF, <CourseLtiPage />)
    expect(notFound()).toBeVisible()
  })

  it("shows neither before the answer", async () => {
    await show(LOADING, admin)
    expect(notFound()).toBeNull()
    expect(screen.queryByText(/admin section/)).toBeNull()
  })

  it("is not remounted when a logout empties the query cache", async () => {
    const mounted = jest.fn()
    const Page = withLtiEnabled(() => {
      useEffect(() => mounted(), [])
      return "content"
    })
    const client = queryClient()
    const page = () => (
      <QueryClientProvider client={client}>
        <Page />
      </QueryClientProvider>
    )
    mockStatus.mockImplementation(ON)
    const { rerender } = render(page())
    await screen.findByText("content")
    mockStatus.mockImplementation(LOADING)
    client.removeQueries()
    rerender(page())
    expect(mounted).toHaveBeenCalledTimes(1)
    expect(screen.getByText("content")).toBeVisible()
  })
})

describe("A teacher", () => {
  it.each([
    { answer: ON, hasTab: true },
    { answer: OFF, hasTab: false },
    { answer: FAILED, hasTab: false },
  ])("has the course's LTI tab only while LTI is on", async ({ answer, hasTab }) => {
    await show(answer, <CourseOtherLayout>content</CourseOtherLayout>)
    expect(screen.getByText(/link-glossary/).textContent?.includes("LTI")).toBe(hasTab)
  })

  it("is warned about publications only while LTI is on", async () => {
    const notice = <PublishedCourseMoveNotice courseId="course-1" name="Physics" />
    expect((await show(OFF, notice)).container).toBeEmptyDOMElement()
    await show(ON, notice)
    expect(screen.getByText("publish-move-title-no-names")).toBeVisible()
  })
})

describe("A learner", () => {
  it("sees the notice of an earlier visit from a platform only while LTI is on", async () => {
    const store = createStore()
    store.set(ltiUnconnectedVisitAtom, {
      platform_name: "School",
      course_path: "/org/uh/courses/physics",
      can_connect: true,
    })
    const off = await show(OFF, <UnconnectedVisitNotice />, { store })
    expect(off.container).toBeEmptyDOMElement()
    await show(ON, <UnconnectedVisitNotice />, { store })
    expect(screen.getByText("read-anonymous-title")).toBeVisible()
  })
})
