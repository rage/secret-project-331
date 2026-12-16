"use client"

import { fireEvent, render, screen } from "@testing-library/react"
import "@testing-library/jest-dom"

import type {
  FuzzyUserSearchResults,
  UserDetail,
  UserStudentNumber,
} from "@/generated/api/types.generated"

import {
  createUser,
  failed,
  fetching,
  fetchingWithPrevious,
  fuzzyResults,
  succeeded,
} from "../__fixtures__/queryFixtures"
import SearchUsersResults from "../SearchUsersResults"
import { deriveSearchUsersState } from "../searchUsersState"

jest.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  Translation: ({ children }: { children: (t: (key: string) => string) => React.ReactNode }) =>
    children((key) => key),
}))

const renderResults = (
  exactQuery: Parameters<typeof deriveSearchUsersState>[0],
  fuzzyQuery: Parameters<typeof deriveSearchUsersState>[1],
  {
    isTooShort = false,
    onRetryFuzzy = jest.fn(),
    studentNumbers = null,
    onRetryStudentNumbers = null,
  }: {
    isTooShort?: boolean
    onRetryFuzzy?: () => void
    studentNumbers?: Map<string, UserStudentNumber> | null
    onRetryStudentNumbers?: (() => void) | null
  } = {},
) =>
  render(
    <SearchUsersResults
      state={deriveSearchUsersState(exactQuery, fuzzyQuery)}
      isTooShort={isTooShort}
      onRetryExact={jest.fn()}
      onRetryFuzzy={onRetryFuzzy}
      studentNumbers={studentNumbers}
      onRetryStudentNumbers={onRetryStudentNumbers}
    />,
  )

describe("SearchUsersResults", () => {
  it("shows only placeholder rows until the exact search answers", () => {
    renderResults(
      fetching<UserDetail[]>(),
      succeeded(fuzzyResults([createUser("similar", "similar@example.com")])),
    )

    expect(screen.queryByText("similar@example.com")).not.toBeInTheDocument()
    expect(screen.queryByRole("link")).not.toBeInTheDocument()
  })

  it("shows exact matches under their own heading while similar users load", () => {
    renderResults(
      succeeded([createUser("exact", "exact@example.com")]),
      fetching<FuzzyUserSearchResults>(),
    )

    expect(screen.getByText("exact@example.com")).toBeInTheDocument()
    expect(screen.getByText("search-users-group-exact")).toBeInTheDocument()
    expect(screen.getByText("search-users-group-similar")).toBeInTheDocument()
  })

  it("lists similar users after the exact matches", () => {
    renderResults(
      succeeded([createUser("exact", "exact@example.com")]),
      succeeded(fuzzyResults([createUser("similar", "similar@example.com")])),
    )

    const emails = screen.getAllByText(/@example\.com$/).map((cell) => cell.textContent)
    expect(emails).toEqual(["exact@example.com", "similar@example.com"])
  })

  it("links each user to their details page", () => {
    renderResults(
      succeeded([createUser("user-1", "user1@example.com")]),
      succeeded(fuzzyResults([])),
    )

    expect(screen.getByRole("link", { name: /user1@example\.com/ })).toHaveAttribute(
      "href",
      "/manage/users/user-1",
    )
  })

  it("marks a user without a name", () => {
    renderResults(
      succeeded([{ ...createUser("user-1"), first_name: null, last_name: " " }]),
      succeeded(fuzzyResults([])),
    )

    expect(screen.getByText("search-users-no-name")).toBeInTheDocument()
  })

  it("says no users were found only after both searches answered", async () => {
    const { rerender } = renderResults(succeeded([]), fetching<FuzzyUserSearchResults>())

    expect(screen.queryByText("search-users-no-users-found")).not.toBeInTheDocument()

    rerender(
      <SearchUsersResults
        state={deriveSearchUsersState(succeeded([]), succeeded(fuzzyResults([])))}
        isTooShort={false}
        onRetryExact={jest.fn()}
        onRetryFuzzy={jest.fn()}
      />,
    )

    expect(await screen.findByText("search-users-no-users-found")).toBeInTheDocument()
  })

  it("asks for a longer term instead of searching", () => {
    renderResults(succeeded([]), succeeded(fuzzyResults([])), { isTooShort: true })

    expect(screen.getByText("search-users-too-short")).toBeInTheDocument()
  })

  it("keeps showing exact matches and offers a retry when the similar-user search fails", () => {
    const onRetryFuzzy = jest.fn()
    renderResults(succeeded([createUser("exact", "exact@example.com")]), failed(), {
      onRetryFuzzy,
    })

    expect(screen.getByText("exact@example.com")).toBeInTheDocument()
    expect(screen.getByText("search-users-similar-failed")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "try-again" }))
    expect(onRetryFuzzy).toHaveBeenCalled()
  })

  it("makes the previous results inert while the new search runs", () => {
    const { container } = renderResults(
      fetchingWithPrevious([createUser("old", "old@example.com")]),
      fetchingWithPrevious(fuzzyResults([])),
    )

    expect(screen.getByText("old@example.com")).toBeInTheDocument()
    expect(container.querySelector("[inert]")).not.toBeNull()
  })

  it("shows a linked student number after the email, and nothing for an unlinked user", () => {
    renderResults(
      succeeded([createUser("linked", "alice@example.com")]),
      succeeded(fuzzyResults([createUser("unlinked", "bob@example.com")])),
      {
        studentNumbers: new Map([
          [
            "linked",
            {
              id: "link-1",
              user_id: "linked",
              student_number: "012345678",
              verified_via: "emailed_link",
            },
          ],
        ]),
      },
    )

    expect(screen.getByText("alice@example.com", { exact: false })).toHaveTextContent(
      "alice@example.comsearch-users-student-number",
    )
    expect(screen.getByText("bob@example.com")).toHaveTextContent(/^bob@example\.com$/)
  })

  it("says when the student numbers could not be loaded and offers a retry", () => {
    const onRetryStudentNumbers = jest.fn()
    renderResults(
      succeeded([createUser("exact", "exact@example.com")]),
      succeeded(fuzzyResults([])),
      {
        onRetryStudentNumbers,
      },
    )

    expect(screen.getByText("search-users-student-numbers-failed")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "try-again" }))
    expect(onRetryStudentNumbers).toHaveBeenCalled()
  })
})
