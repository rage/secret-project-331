"use client"

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen } from "@testing-library/react"
import React, { useEffect } from "react"

import OnlyRenderIfPermissions from "../OnlyRenderIfPermissions"

let resolveUserInfo: (user: { user_id: string }) => void = () => {}
const mockPostAuthAuthorize = jest.fn(() => Promise.resolve({ data: true }))

jest.mock("../../generated/auth-api/sdk.generated", () => ({
  postAuthAuthorize: () => mockPostAuthAuthorize(),
}))
jest.mock("../../generated/auth-api/@tanstack/react-query.generated", () => ({
  getAuthUserInfoOptions: () => ({
    queryKey: ["user-info"],
    queryFn: () =>
      new Promise((resolve) => {
        resolveUserInfo = resolve
      }),
  }),
}))
jest.mock("../../init/registerAuthApiClients", () => ({}))
jest.mock("../../contexts/LoginStateContext", () => ({
  __esModule: true,
  default: jest.requireActual<typeof React>("react").createContext({ signedIn: true }),
}))

describe("OnlyRenderIfPermissions", () => {
  test("mounts its children once, after the user is known", async () => {
    const mounts = jest.fn()
    const Child = () => {
      useEffect(() => mounts(), [])
      return <p>allowed</p>
    }
    render(
      <QueryClientProvider client={new QueryClient()}>
        <OnlyRenderIfPermissions
          action={{ type: "edit" }}
          resource={{ type: "global_permissions" }}
        >
          <Child />
        </OnlyRenderIfPermissions>
      </QueryClientProvider>,
    )
    await act(() => Promise.resolve())
    await act(() => {
      resolveUserInfo({ user_id: "user-1" })
      return Promise.resolve()
    })

    expect(await screen.findByText("allowed")).toBeInTheDocument()
    expect(mounts).toHaveBeenCalledTimes(1)
    expect(mockPostAuthAuthorize).toHaveBeenCalledTimes(1)
  })
})
