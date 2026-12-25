"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import LtiPlatformPage from "@/app/(layout)/manage/lti/platforms/[id]/page"
import LtiToolPage from "@/app/(layout)/manage/lti/tools/[id]/page"
import { DialogProvider } from "@/shared-module/components"

const SCOPE = "https://purl.imsglobal.org/spec/lti-ags/scope/score"
const REASON = "registration-activate-unsaved"

const mockTool = {
  id: "id",
  created_at: "",
  updated_at: "1",
  state: "pending",
  name: "Tool",
  client_id: "client",
  login_url: "https://tool.example.com/login",
  target_link_uri: "https://tool.example.com/launch",
  redirect_uris: ["https://tool.example.com/launch"],
  jwks_url: "https://tool.example.com/jwks",
  allowed_scopes: [SCOPE],
  share_name: false,
  share_email: false,
  allow_media_capture: false,
  custom_parameters: { tenant: "1" },
}
const mockPlatform = {
  id: "id",
  created_at: "",
  updated_at: "1",
  state: "pending",
  name: "Moodle",
  issuer: "https://moodle.example.com",
  client_id: "client",
  auth_login_url: "https://moodle.example.com/auth",
  auth_token_url: "https://moodle.example.com/token",
  jwks_url: "https://moodle.example.com/jwks",
  extra_origins: [],
}
let mockSaved: Record<string, unknown> = {}
const mockSave = jest.fn()
let mockDeployments: { id: string; deployment_id: string }[] = []
let mockOffered: string[] = []
const mockCreateLink = jest.fn()
const mockSetState = jest.fn()

// Declarations, because the mocked module is made before the constants of this file.
function mockQuery(name: string, data: () => unknown) {
  return () => ({ queryKey: [name], queryFn: () => Promise.resolve(data()) })
}
function mockUpdate() {
  return {
    mutationFn: ({ body }: { body: { registration: Record<string, unknown> } }) => {
      mockSave(body)
      mockSaved = { ...mockSaved, ...body.registration, updated_at: "2" }
      return Promise.resolve(mockSaved)
    },
  }
}
function mockStateChange() {
  return {
    mutationFn: ({ body }: { body: { state: string } }) => {
      mockSetState(body)
      mockSaved = { ...mockSaved, state: body.state, updated_at: "3" }
      return Promise.resolve(mockSaved)
    },
  }
}
function mockDraftUpdate() {
  return {
    mutationFn: ({ body }: { body: { draft: Record<string, unknown> } }) => {
      mockSaved = { ...mockSaved, ...body.draft, updated_at: "2" }
      return Promise.resolve(mockSaved)
    },
  }
}
function mockLinkCreation() {
  return {
    mutationFn: () => {
      mockSaved = { ...mockSaved, updated_at: "link" }
      return Promise.resolve(mockCreateLink())
    },
  }
}
function mockUnused() {
  return { mutationFn: () => Promise.reject(new Error("not used")) }
}

jest.mock("next/navigation", () => ({
  useParams: () => ({ id: "id" }),
  useRouter: () => ({ push: jest.fn() }),
}))
jest.mock(
  "@/components/lti/health/PlatformConnectionCheck",
  () =>
    ({ platformId }: { platformId: string }) => <p>connection check of {platformId}</p>,
)
jest.mock("@/components/lti/registrations/ToolCheck", () => () => null)
jest.mock("@/components/lti/registrations/ToolDeployments", () => () => null)
jest.mock("@/components/lti/registrations/PlatformSetupValues", () => () => null)
jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getLtiToolRegistrationOptions: mockQuery("tool", () => ({
    registration: mockSaved,
    deployments: [],
  })),
  getLtiPlatformRegistrationOptions: mockQuery("platform", () => ({
    registration: mockSaved,
    deployments: mockDeployments,
    sending_pause: null,
  })),
  getLtiToolSetupValuesOptions: mockQuery("setup", () => ({
    issuer: "",
    client_id: "",
    deployment_id: "",
    auth_url: "",
    token_url: "",
    token_audience: "",
    jwks_url: "",
    test_launch_url: "",
  })),
  listLtiToolGrantableScopesOptions: mockQuery("scopes", () => mockOffered),
  updateLtiToolRegistrationMutation: mockUpdate,
  updateLtiPlatformRegistrationMutation: mockUpdate,
  updateLtiPlatformDraftMutation: mockDraftUpdate,
  createLtiPlatformRegistrationLinkMutation: mockLinkCreation,
  addLtiPlatformDeploymentMutation: mockUnused,
  deleteLtiPlatformDeploymentMutation: mockUnused,
  setLtiToolRegistrationStateMutation: mockStateChange,
  setLtiPlatformRegistrationStateMutation: mockStateChange,
  deleteLtiToolRegistrationMutation: mockUnused,
  deleteLtiPlatformRegistrationMutation: mockUnused,
}))

// Text and label queries, because role queries work out the name of every button on the page.
const activate = () => screen.getByText("registration-activate").closest("button")
const nameField = () => screen.getByLabelText(/^registration-name/)

async function expectActivation(isAllowed: boolean) {
  if (isAllowed) {
    await waitFor(() => expect(activate()).toBeEnabled())
    expect(screen.queryByText(REASON)).not.toBeInTheDocument()
  } else {
    await waitFor(() => expect(activate()).toBeDisabled())
    expect(screen.getByText(REASON)).toBeInTheDocument()
  }
}

function renderPage(Page: React.ComponentType) {
  const client = new QueryClient()
  const { unmount } = render(
    <QueryClientProvider client={client}>
      <DialogProvider>
        <Page />
      </DialogProvider>
    </QueryClientProvider>,
  )
  return { client, unmount }
}

async function open(Page: React.ComponentType, registration: Record<string, unknown>) {
  mockSaved = registration
  renderPage(Page)
  await screen.findByLabelText(/^registration-name/)
  await expectActivation(true)
}

beforeEach(() => {
  jest.clearAllMocks()
  mockDeployments = []
  mockOffered = []
})

describe.each([
  { kind: "tool", Page: LtiToolPage, registration: mockTool },
  { kind: "platform", Page: LtiPlatformPage, registration: mockPlatform },
])("activating a $kind with unsaved changes", ({ Page, registration }) => {
  it("is blocked until the edit is undone", async () => {
    await open(Page, registration)
    fireEvent.change(nameField(), { target: { value: "Edited" } })
    await expectActivation(false)
    fireEvent.change(nameField(), { target: { value: registration.name } })
    await expectActivation(true)
  })

  it("is blocked until the edit is saved", async () => {
    await open(Page, registration)
    fireEvent.change(nameField(), { target: { value: "Edited" } })
    await expectActivation(false)
    fireEvent.click(screen.getByText("registration-save"))
    await screen.findByRole("heading", { name: "Edited" })
    await expectActivation(true)
    expect(nameField()).toHaveValue("Edited")
  })
})

describe.each([
  { kind: "tool", Page: LtiToolPage, registration: mockTool },
  { kind: "platform", Page: LtiPlatformPage, registration: mockPlatform },
])("deactivating a $kind", ({ Page, registration }) => {
  it("keeps unsaved edits and blocks activating them", async () => {
    mockSaved = { ...registration, state: "active" }
    renderPage(Page)
    await screen.findByDisplayValue(registration.name)
    fireEvent.change(nameField(), { target: { value: "Edited" } })
    fireEvent.click(screen.getByText("registration-deactivate"))
    const dialog = await screen.findByRole("alertdialog")
    fireEvent.click(within(dialog).getByRole("button", { name: "registration-deactivate" }))
    await waitFor(() => expect(mockSetState).toHaveBeenCalledWith({ state: "inactive" }))
    await screen.findByText("registration-activate")
    expect(nameField()).toHaveValue("Edited")
    await expectActivation(false)
  })
})

describe("the platform page", () => {
  it("shows what is trusted, and activates the version shown", async () => {
    mockDeployments = [{ id: "row", deployment_id: "deployment-7" }]
    await open(LtiPlatformPage, { ...mockPlatform, extra_origins: ["https://school.example.com"] })
    fireEvent.click(screen.getByText("registration-activate"))
    const dialog = await screen.findByRole("dialog")
    for (const value of [
      mockPlatform.issuer,
      mockPlatform.client_id,
      mockPlatform.auth_login_url,
      mockPlatform.auth_token_url,
      mockPlatform.jwks_url,
      "https://school.example.com",
      "deployment-7",
    ]) {
      expect(within(dialog).getByText(value)).toBeInTheDocument()
    }
    fireEvent.click(within(dialog).getByRole("button", { name: "registration-activate" }))
    await waitFor(() =>
      expect(mockSetState).toHaveBeenCalledWith({ state: "active", updated_at: "1" }),
    )
  })

  it("saves another issuer only once it is confirmed to be the same platform", async () => {
    await open(LtiPlatformPage, mockPlatform)
    const issuer = "https://new.example.com"
    fireEvent.change(screen.getByLabelText(/^registration-issuer/), { target: { value: issuer } })
    for (const { button, saves } of [
      { button: "dialog.decline", saves: 0 },
      { button: "registration-save", saves: 1 },
    ]) {
      fireEvent.click(screen.getByText("registration-save"))
      const dialog = await screen.findByRole("alertdialog")
      expect(within(dialog).getByText("registration-issuer-confirm-title")).toBeInTheDocument()
      fireEvent.click(within(dialog).getByRole("button", { name: button }))
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument())
      await waitFor(() => expect(mockSave).toHaveBeenCalledTimes(saves))
    }
    expect(mockSave.mock.calls[0][0].registration.issuer).toBe(issuer)
  })

  it("can be activated after a save that the API trimmed back to what it was", async () => {
    await open(LtiPlatformPage, mockPlatform)
    fireEvent.change(nameField(), { target: { value: " Moodle " } })
    await expectActivation(false)
    mockSave.mockImplementationOnce((body: { registration: { name: string } }) => {
      body.registration.name = body.registration.name.trim()
    })
    fireEvent.click(screen.getByText("registration-save"))
    await expectActivation(true)
    expect(nameField()).toHaveValue("Moodle")
  })

  it("keeps a draft's link and edits until the draft is saved, and caches the link nowhere", async () => {
    const url = "https://courses.example.com/api/v0/lti/tool/register?token=secret"
    mockCreateLink.mockReturnValue({ url, expires_at: "2026-01-08T10:00:00Z" })
    mockSaved = { id: "id", updated_at: "1", state: "pending", name: "Draft", extra_origins: [] }
    const { client, unmount } = renderPage(LtiPlatformPage)
    await screen.findByDisplayValue("Draft")
    expect(screen.queryByText("registration-activate")).not.toBeInTheDocument()
    fireEvent.change(nameField(), { target: { value: "Edited" } })
    fireEvent.click(screen.getByText("registration-create-link"))
    expect(await screen.findByText(url)).toBeInTheDocument()
    expect(nameField()).toHaveValue("Edited")
    const queries = client.getQueryCache().getAll()
    expect(JSON.stringify(queries.map((query) => query.state.data))).not.toContain("secret")
    expect(window.location.href).not.toContain("secret")
    expect(JSON.stringify([window.localStorage, window.sessionStorage])).not.toContain("secret")

    fireEvent.click(screen.getByText("registration-save"))
    await screen.findByRole("heading", { name: "Edited" })
    expect(screen.queryByText(url)).not.toBeInTheDocument()
    fireEvent.click(screen.getByText("registration-create-link"))
    await screen.findByText(url)
    unmount()
    await waitFor(() => {
      const kept = client.getMutationCache().getAll()
      expect(JSON.stringify(kept.map((mutation) => mutation.state.data))).not.toContain("secret")
    })
  })

  it("shows the connection check of its platform", async () => {
    await open(LtiPlatformPage, mockPlatform)
    expect(screen.getByText("connection check of id")).toBeInTheDocument()
  })
})

describe("the services of a tool", () => {
  it("block activation while a box differs from what is saved", async () => {
    mockOffered = [SCOPE, "offered"]
    await open(LtiToolPage, mockTool)
    for (const name of ["registration-scope-score", "offered"]) {
      fireEvent.click(screen.getByLabelText(name))
      await expectActivation(false)
      fireEvent.click(screen.getByLabelText(name))
      await expectActivation(true)
    }
  })

  it("are kept by an edit of something else", async () => {
    mockOffered = [SCOPE]
    await open(LtiToolPage, mockTool)
    expect(screen.getByLabelText("registration-scope-score")).toBeChecked()
    fireEvent.change(nameField(), { target: { value: "Edited" } })
    fireEvent.click(screen.getByText("registration-save"))
    await waitFor(() => expect(mockSave).toHaveBeenCalled())
    expect(mockSave.mock.calls[0][0].registration.allowed_scopes).toEqual([SCOPE])
  })

  it("are not shown when there are none to choose from", async () => {
    await open(LtiToolPage, { ...mockTool, allowed_scopes: [] })
    expect(screen.queryByText("registration-scopes")).not.toBeInTheDocument()
  })
})
