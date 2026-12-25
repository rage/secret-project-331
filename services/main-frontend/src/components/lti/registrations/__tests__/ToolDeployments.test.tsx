"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import ToolDeployments from "../ToolDeployments"

const mockAdd = jest.fn()

// Declarations, because the mocked module is made before the constants of this file.
function mockQuery(name: string, data: (options?: { path: Record<string, string> }) => unknown) {
  return (options?: { path: Record<string, string> }) => ({
    queryKey: [name, options?.path],
    queryFn: () => Promise.resolve(data(options)),
  })
}

jest.mock("@/hooks/useAllOrganizationsQuery", () => () => ({
  data: [
    { id: "a", name: "Organization A" },
    { id: "b", name: "Organization B" },
  ],
}))
jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getOrganizationCoursesOptions: mockQuery("courses", (options) =>
    options?.path.organization_id === "a"
      ? [{ id: "course-of-a", name: "Course X" }]
      : [{ id: "course-of-b", name: "Course Y" }],
  ),
  addLtiToolDeploymentMutation: () => ({
    mutationFn: ({ body }: { body: unknown }) => {
      mockAdd(body)
      return Promise.resolve({})
    },
  }),
  deleteLtiToolDeploymentMutation: () => ({ mutationFn: () => Promise.resolve({}) }),
}))

async function choose(label: string, option: string) {
  const field = screen.getByText(label, { selector: "label, span" }).closest("div")
  const trigger = within(field as HTMLElement).getByRole("button")
  // An empty list does not open, so press until the options have loaded.
  await waitFor(() => {
    if (screen.queryByRole("listbox") === null) {
      fireEvent.click(trigger)
    }
    expect(screen.getByRole("option", { name: option })).toBeInTheDocument()
  })
  fireEvent.click(screen.getByRole("option", { name: option }))
  await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument())
}

const add = () => fireEvent.click(screen.getByText("registration-add-deployment"))

describe("adding a course deployment", () => {
  it("forgets the course when the organization changes", async () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <ToolDeployments toolId="tool" deployments={[]} onChange={jest.fn()} />
      </QueryClientProvider>,
    )
    await choose("registration-available-in", "registration-option-course")
    await choose("registration-organization", "Organization A")
    await choose("registration-course", "Course X")
    await choose("registration-organization", "Organization B")

    add()
    await screen.findByText("registration-required")
    expect(mockAdd).not.toHaveBeenCalled()

    await choose("registration-course", "Course Y")
    add()
    await waitFor(() =>
      expect(mockAdd).toHaveBeenCalledWith({ organization_id: null, course_id: "course-of-b" }),
    )
    expect(mockAdd).toHaveBeenCalledTimes(1)
  })
})
