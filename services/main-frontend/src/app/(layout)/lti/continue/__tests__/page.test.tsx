"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { StrictMode, useState } from "react"

import LoginPage from "@/app/(layout)/login/page"
import { confirmLtiLink, lookAtLtiLaunch, openLtiLaunch } from "@/generated/api/sdk.generated"
import type { LtiContinueStep, LtiLinkParties, LtiReading } from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import LtiContinuePage from "../page"

let mockSearch = ""
const mockReplace = jest.fn()
const mockPush = jest.fn()
jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: true, isLoading: false }),
}))
jest.mock("next/navigation", () => ({
  usePathname: () => "/login",
  useRouter: () => ({ replace: mockReplace, push: mockPush }),
  useSearchParams: () => new URLSearchParams(mockSearch),
}))
const mockLogout = jest.fn()
jest.mock("@/shared-module/common/hooks/useLogout", () => ({
  __esModule: true,
  default: () => ({ logout: mockLogout }),
}))
jest.mock("@/hooks/useLoginFlow", () => ({
  useLoginFlow: () => ({ step: { step: "credentials" } }),
}))
jest.mock("@/shared-module/common/hooks/usePageTitle", () => ({ usePageTitle: () => {} }))
jest.mock("@/generated/api/sdk.generated", () => ({
  openLtiLaunch: jest.fn(),
  lookAtLtiLaunch: jest.fn(),
  confirmLtiLink: jest.fn(),
}))

const mockOpen = openLtiLaunch as unknown as jest.Mock<
  Promise<LtiContinueStep>,
  [{ body: { code: string } }]
>
const mockLook = lookAtLtiLaunch as unknown as jest.Mock<Promise<LtiContinueStep>>
const mockConfirm = confirmLtiLink as unknown as jest.Mock<Promise<LtiContinueStep>>

const parties: LtiLinkParties = {
  platform_name: "Mock Moodle",
  platform_user_name: "Maija Mallikas",
  account_email: "maija@example.com",
}
const PAGE = "/org/uh/courses/open/chapter-1"
const RETURN_LINK = { platform_name: "Mock Moodle", url: "https://moodle.example/back" }
const READING: LtiReading = {
  platform_name: "Mock Moodle",
  path: PAGE,
  return_link: RETURN_LINK,
}
const REFERENCE = "6b3c1f0e-8f3c-4f0e-9a51-0c6f3c1d2e4f"

function renderPage(search: string, signedIn: boolean) {
  mockSearch = search
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <LoginStateContext.Provider
          value={{ isLoading: false, refresh: () => Promise.resolve(), signedIn }}
        >
          <LtiContinuePage />
        </LoginStateContext.Provider>
      </QueryClientProvider>
    </StrictMode>,
  )
}

/** Counts and stops the page loads that jsdom cannot do. */
function mockPageLoads(): jest.Mock<void, [string]> {
  const key = Object.getOwnPropertySymbols(window.location).find((it) => it.description === "impl")
  const location = (window.location as unknown as Record<symbol, Location>)[key as symbol]!
  const onLoad = jest.fn<void, [string]>()
  location.assign = onLoad
  location.replace = onLoad
  return onLoad
}

let signedIn: boolean | undefined
let showSignedIn: (value: boolean | undefined) => void

const Site: React.FC<{ path: string }> = ({ path }) => {
  const [shown, setShown] = useState(signedIn)
  showSignedIn = (value) => {
    signedIn = value
    act(() => setShown(value))
  }
  return (
    <LoginStateContext.Provider
      value={{ isLoading: false, refresh: () => Promise.resolve(), signedIn: shown }}
    >
      {path === "/login" ? <LoginPage /> : <LtiContinuePage />}
    </LoginStateContext.Provider>
  )
}

/** Loads the address as a browser does, with no state left from the page before. */
const load = (address: string) => {
  const { pathname, search } = new URL(address, "https://example.com")
  window.history.replaceState(null, "", pathname + search)
  mockSearch = search
  return render(
    <StrictMode>
      <QueryClientProvider client={new QueryClient()}>
        <Site path={pathname} />
      </QueryClientProvider>
    </StrictMode>,
  )
}

const settle = () =>
  act(
    () =>
      new Promise<void>((resolve) => {
        setTimeout(resolve, 20)
      }),
  )

const stored = (key: string) => JSON.parse(window.sessionStorage.getItem(key) ?? "null")
const storedReturnLink = () => stored("lti-return-link")
const storedVisit = () => stored("lti-unconnected-visit")

beforeEach(() => {
  jest.resetAllMocks()
  window.sessionStorage.clear()
  window.history.replaceState(null, "", "/lti/continue?code=first")
})

// The global react-i18next mock returns translation keys.
describe("LTI continue page", () => {
  it("asks to log in and keeps the code when the content needs an account", async () => {
    mockLook.mockResolvedValue({ status: "sign_in" })
    renderPage("code=first", false)
    const returnTo = encodeURIComponent("/lti/continue?code=first")
    expect(await screen.findByRole("link", { name: "link-sign-in-button" })).toHaveAttribute(
      "href",
      expect.stringContaining(`/login?return_to=${returnTo}`),
    )
    expect(screen.getByRole("link", { name: "link-sign-up" })).toHaveAttribute(
      "href",
      expect.stringContaining(`/signup?return_to=${returnTo}`),
    )
    expect(screen.queryByRole("button", { name: "read-without-signing-in" })).toBeNull()
    expect(mockLook).toHaveBeenCalledTimes(1)
    expect(mockOpen).not.toHaveBeenCalled()
  })

  it("offers no login after an error, because the code may be spent", async () => {
    mockLook.mockRejectedValue(new Error("offline"))
    renderPage("code=first", false)
    expect(await screen.findByRole("heading", { level: 1 })).toBeVisible()
    expect(screen.queryByRole("link", { name: "link-sign-in-button" })).toBeNull()
    expect(screen.queryByRole("link", { name: "link-sign-up" })).toBeNull()
  })

  it("lets a visitor read a public course, which the course says is not reported", async () => {
    mockLook.mockResolvedValue({ status: "sign_in", reading: READING })
    renderPage("code=first", false)
    const readButton = await screen.findByRole("button", { name: "read-without-signing-in" })
    expect(screen.getByRole("link", { name: "link-sign-in-button" })).toBeVisible()
    expect(storedVisit()).toBeNull()
    fireEvent.click(readButton)
    expect(mockPush.mock.calls).toEqual([[PAGE]])
    expect(storedVisit()).toMatchObject({ platform_name: "Mock Moodle", can_connect: true })
    expect(storedReturnLink()).toMatchObject({ ...RETURN_LINK, is_signed_in: false })
  })

  it.each([
    { is_preview_user: false, body: "read-anonymous-body" },
    { is_preview_user: true, body: "read-preview-user-body" },
  ])("offers only to read when the platform names nobody ($body)", async (it) => {
    const { is_preview_user, body } = it
    mockOpen.mockResolvedValue({ status: "read_only", reading: READING, is_preview_user })
    renderPage("code=first", true)
    expect(await screen.findByText(body)).toBeVisible()
    fireEvent.click(screen.getByRole("button", { name: "read-material" }))
    expect(mockPush.mock.calls).toEqual([[PAGE]])
    expect(storedVisit()).toMatchObject({ platform_name: "Mock Moodle", can_connect: false })
  })

  it("forgets that nothing was reported once a launch opens connected", async () => {
    window.sessionStorage.setItem(
      "lti-unconnected-visit",
      JSON.stringify({ platform_name: "Mock Moodle", expires_at: Date.now() + 1e6 }),
    )
    mockOpen.mockResolvedValue({ status: "opened", path: PAGE })
    renderPage("code=first", true)
    await waitFor(() => expect(mockReplace).toHaveBeenCalledWith(PAGE))
    expect(storedVisit()).toBeNull()
  })

  it("spends the code once and goes on when the account is linked", async () => {
    mockOpen.mockResolvedValue({ status: "opened", path: "/org/uh/exams/1" })
    renderPage("code=first", true)
    await waitFor(() => expect(mockReplace).toHaveBeenCalledWith("/org/uh/exams/1"))
    expect(mockOpen).toHaveBeenCalledTimes(1)
    expect(mockOpen).toHaveBeenCalledWith({ body: { code: "first" } })
  })

  it("keeps the way back of the latest launch only", async () => {
    const path = "/org/uh/exams/1"
    mockOpen.mockResolvedValue({ status: "opened", path, return_link: RETURN_LINK })
    const { unmount } = renderPage("code=first", true)
    await waitFor(() => expect(mockReplace).toHaveBeenCalled())
    expect(storedReturnLink()).toMatchObject({ ...RETURN_LINK, is_signed_in: true })
    unmount()

    mockOpen.mockResolvedValue({ status: "opened", path })
    renderPage("code=second", true)
    await waitFor(() => expect(storedReturnLink()).toBeNull())
  })

  it("names both sides and links only when the learner confirms", async () => {
    mockOpen.mockResolvedValue({
      status: "confirm_link",
      user_id: "user-1",
      parties,
    })
    mockConfirm.mockResolvedValue({ status: "opened", path: "/org/uh/exams/1" })
    renderPage("code=first", true)

    const confirmButton = await screen.findByRole("button", { name: "link-confirm-button" })
    expect(screen.getByText("Mock Moodle")).toBeVisible()
    expect(screen.getByText("Maija Mallikas")).toBeVisible()
    expect(screen.getByText("maija@example.com")).toBeVisible()
    expect(screen.getByText("link-confirm-permanent-body")).toBeVisible()
    expect(mockConfirm).not.toHaveBeenCalled()

    fireEvent.click(confirmButton)
    await waitFor(() => expect(mockReplace).toHaveBeenCalledWith("/org/uh/exams/1"))
    expect(mockConfirm).toHaveBeenCalledWith({
      body: { code: "first", user_id: "user-1" },
    })
  })

  it.each([
    { name: "Maija", email: null, shown: "Maija", isWarned: false },
    {
      name: null,
      email: "maija@moodle.example.com",
      shown: "maija@moodle.example.com",
      isWarned: false,
    },
    { name: null, email: null, shown: "link-platform-user-unknown", isWarned: true },
  ])("says whose platform user it is, or warns ($shown)", async ({ name, email, ...expected }) => {
    mockOpen.mockResolvedValue({
      status: "confirm_link",
      user_id: "user-1",
      parties: { ...parties, platform_user_name: name, platform_user_email: email },
    })
    renderPage("code=first", true)
    expect(await screen.findByText(expected.shown)).toBeVisible()
    const warnings = screen.queryAllByText("link-unknown-user-title")
    expect(warnings).toHaveLength(expected.isWarned ? 1 : 0)
    expect(screen.getByRole("button", { name: "link-confirm-button" })).toBeEnabled()
  })

  it("shows what a confirmation was refused for and moves focus to it", async () => {
    mockOpen.mockResolvedValue({
      status: "confirm_link",
      user_id: "user-1",
      parties: { ...parties, platform_user_name: null },
    })
    mockConfirm.mockResolvedValue({
      status: "account_conflict",
      conflict: "platform_user_linked",
      parties,
      reference_id: REFERENCE,
    })
    renderPage("code=first", true)
    fireEvent.click(await screen.findByRole("button", { name: "link-confirm-button" }))

    const heading = await screen.findByRole("heading", { name: "link-conflict-title" })
    await waitFor(() => expect(heading).toHaveFocus())
    expect(screen.getByText("link-conflict-platform-user")).toBeVisible()
    expect(screen.getByRole("button", { name: "link-log-out-and-switch" })).toBeEnabled()
    expect(screen.getByText(REFERENCE)).toBeVisible()
  })

  it("explains an error from the URL and shows nothing else the URL says", () => {
    const { unmount } = renderPage(
      `error=target_not_published&reference=${REFERENCE}&problem=content`,
      false,
    )
    expect(screen.getByText("link-error-content")).toBeVisible()
    expect(screen.getByText(REFERENCE)).toBeVisible()
    unmount()

    renderPage("error=call+this+number&reference=call+this+number&problem=call+this+number", false)
    expect(screen.getByText("link-error-internal")).toBeVisible()
    expect(screen.queryByText(/call this number/)).not.toBeInTheDocument()
  })

  describe("switching accounts", () => {
    const cards = {
      "Use another account": {
        button: "link-use-another-account",
        step: { status: "confirm_link", user_id: "user-1", parties },
      },
      "Log out and switch": {
        button: "link-log-out-and-switch",
        step: {
          status: "account_conflict",
          conflict: "platform_user_linked",
          parties,
          reference_id: REFERENCE,
        },
      },
    } as const
    /** What a launch gets without an account. */
    const targets: Record<string, LtiContinueStep> = {
      "a public course": { status: "sign_in", reading: READING },
      "an exam": { status: "sign_in" },
    }
    const cases = Object.keys(targets).flatMap((target) =>
      (Object.keys(cards) as (keyof typeof cards)[]).map((card) => ({ target, card })),
    )

    let loads: jest.Mock<void, [string]>

    const answerWith = (step: (typeof cards)[keyof typeof cards]["step"], target: string) => {
      mockOpen.mockResolvedValue(step)
      mockLook.mockResolvedValue(targets[target]!)
    }

    beforeEach(() => {
      signedIn = true
      loads = mockPageLoads()
      // As `useLogout`, which empties the query cache before it asks again.
      mockLogout.mockImplementation(async () => {
        await Promise.resolve()
        showSignedIn(undefined)
        await Promise.resolve()
        showSignedIn(false)
        await Promise.resolve()
      })
    })

    it.each(cases)("opens $target once per account ($card)", async ({ target, card }) => {
      answerWith(cards[card].step, target)
      const first = load("/lti/continue?code=first")
      fireEvent.click(await screen.findByRole("button", { name: cards[card].button }))
      await waitFor(() => expect(loads).toHaveBeenCalled())
      await settle()

      expect(mockLook).not.toHaveBeenCalled()
      expect(mockReplace).not.toHaveBeenCalled()
      expect(loads).toHaveBeenCalledTimes(1)
      const login = loads.mock.calls[0]![0]
      const back = "/lti/continue?code=first"
      expect(new URL(login, "https://example.com").searchParams.get("return_to")).toBe(back)
      first.unmount()

      const loginPage = load(login)
      await settle()
      expect(mockPush).not.toHaveBeenCalled()
      showSignedIn(true)
      expect(mockPush.mock.calls).toEqual([[back]])
      loginPage.unmount()

      load(back)
      expect(await screen.findByRole("button", { name: cards[card].button })).toBeEnabled()
      await settle()
      expect(mockOpen.mock.calls.map(([{ body }]) => body.code)).toEqual(["first", "first"])
      expect(mockLook).not.toHaveBeenCalled()
      expect(mockLogout).toHaveBeenCalledTimes(1)
      expect(loads).toHaveBeenCalledTimes(1)
    })

    it.each(cases)(
      "waits for the learner after a logout that failed, at $target ($card)",
      async ({ target, card }) => {
        answerWith(cards[card].step, target)
        // `useLogout` reports the failure itself, and the learner stays logged in.
        mockLogout.mockResolvedValue(undefined)
        const first = load("/lti/continue?code=first")
        fireEvent.click(await screen.findByRole("button", { name: cards[card].button }))
        await waitFor(() => expect(loads).toHaveBeenCalled())
        first.unmount()

        // The login page sends someone who is logged in straight back.
        const loginPage = load(loads.mock.calls[0]![0])
        await waitFor(() => expect(mockPush).toHaveBeenCalled())
        const back = mockPush.mock.calls[0]![0]
        loginPage.unmount()

        load(back)
        const again = await screen.findByRole("button", { name: cards[card].button })
        await settle()
        expect(mockOpen.mock.calls.map(([{ body }]) => body.code)).toEqual(["first", "first"])
        expect(mockLogout).toHaveBeenCalledTimes(1)
        expect(loads).toHaveBeenCalledTimes(1)
        expect(mockLook).not.toHaveBeenCalled()

        fireEvent.click(again)
        await waitFor(() => expect(loads).toHaveBeenCalledTimes(2))
      },
    )

    it("shows the card again if the logout throws", async () => {
      const { button, step } = cards["Use another account"]
      answerWith(step, "a public course")
      mockLogout.mockRejectedValueOnce(new Error("offline"))
      load("/lti/continue?code=first")
      fireEvent.click(await screen.findByRole("button", { name: button }))
      await waitFor(() => expect(mockLogout).toHaveBeenCalledTimes(1))
      await settle()
      fireEvent.click(await screen.findByRole("button", { name: button }))
      await waitFor(() => expect(loads).toHaveBeenCalledTimes(1))
    })
  })
})
