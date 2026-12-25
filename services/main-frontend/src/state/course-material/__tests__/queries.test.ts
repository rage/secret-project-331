import { AppApiError } from "@/shared-module/common/errors/AppApiError"

import { examQueryAtom, materialQueryAtom } from "../queries"

interface QueryAtomStub {
  optionsFor: (get: () => null) => { retry: (failureCount: number, error: Error) => boolean }
}

// Jest can't load the real one, which is ESM.
jest.mock("jotai-tanstack-query", () => ({
  atomWithQuery: (optionsFor: unknown) => ({ optionsFor }),
}))
jest.mock("@/generated/course-material-api/sdk.generated", () => ({}))
jest.mock("@/generated/course-material-api/@tanstack/react-query.generated", () => ({}))

const errorWithStatus = (status: number) => new AppApiError({ kind: "api", status })

describe.each([
  ["course page", materialQueryAtom],
  ["exam", examQueryAtom],
])("the %s query", (_name, atom) => {
  const { retry } = (atom as unknown as QueryAtomStub).optionsFor(() => null)

  beforeEach(() => {
    jest.spyOn(console, "warn").mockImplementation(() => undefined)
    jest.spyOn(console, "info").mockImplementation(() => undefined)
  })

  test.each([401, 403, 404])("shows a %d at once", (status) => {
    expect(retry(0, errorWithStatus(status))).toBe(false)
  })

  test("retries a server error", () => {
    expect(retry(0, errorWithStatus(500))).toBe(true)
  })
})
