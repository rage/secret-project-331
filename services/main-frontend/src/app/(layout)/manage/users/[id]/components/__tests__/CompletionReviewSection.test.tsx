"use client"

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import "@testing-library/jest-dom"
import { render, screen, waitFor } from "@testing-library/react"

import { getUserSuspectedCheatersOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { UserSuspectedCheaterInfo } from "@/generated/api/types.generated"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"
import useUserInfo from "@/shared-module/common/hooks/useUserInfo"

import CompletionReviewSection from "../CompletionReviewSection"

jest.mock("react-i18next", () => ({
  ...jest.requireActual("react-i18next"),
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
}))
jest.mock("@/shared-module/common/hooks/useAuthorizeMultiple")
jest.mock("@/shared-module/common/hooks/useUserInfo")

const VIEWER_ID = "11111111-1111-4111-8111-111111111111"
const STUDENT_ID = "22222222-2222-4222-8222-222222222222"

const RECORD: UserSuspectedCheaterInfo = {
  course_id: "33333333-3333-4333-8333-333333333333",
  status: "Flagged",
  total_points: 10,
  total_duration_seconds: 60,
  threshold_seconds: 3600,
  first_flagged_at: "2026-12-01T10:00:00Z",
}

const renderSection = (options: {
  mayReview: boolean
  userId: string
  records?: UserSuspectedCheaterInfo[]
}) => {
  jest.mocked(useAuthorizeMultiple).mockReturnValue({
    data: [options.mayReview],
  } as ReturnType<typeof useAuthorizeMultiple>)
  jest.mocked(useUserInfo).mockReturnValue({
    data: { user_id: VIEWER_ID },
  } as ReturnType<typeof useUserInfo>)
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  })
  client.setQueryData(
    getUserSuspectedCheatersOptions({ path: { user_id: options.userId } }).queryKey,
    options.records ?? [],
  )
  return render(
    <QueryClientProvider client={client}>
      <CompletionReviewSection userId={options.userId} enrollments={[]} />
    </QueryClientProvider>,
  )
}

describe("CompletionReviewSection", () => {
  test("tells a viewer without the review permission that the reviews are hidden", async () => {
    renderSection({ mayReview: false, userId: STUDENT_ID })
    expect(await screen.findByText("completion-review-hidden")).toBeInTheDocument()
  })

  test("says the same on the viewer's own page, whatever their permission", async () => {
    renderSection({ mayReview: true, userId: VIEWER_ID })
    expect(await screen.findByText("completion-review-hidden")).toBeInTheDocument()
  })

  test("shows a reviewer nothing when there is nothing to review", async () => {
    renderSection({ mayReview: true, userId: STUDENT_ID })
    await waitFor(() => expect(screen.queryByText("completion-review")).not.toBeInTheDocument())
    expect(screen.queryByText("completion-review-hidden")).not.toBeInTheDocument()
  })

  test("shows a reviewer the records", async () => {
    renderSection({ mayReview: true, userId: STUDENT_ID, records: [RECORD] })
    expect(await screen.findByText("status-flagged")).toBeInTheDocument()
    expect(screen.queryByText("completion-review-hidden")).not.toBeInTheDocument()
  })
})
