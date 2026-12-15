"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type {
  AdminLinkingCandidate,
  AdminLinkingCandidates,
  AdminLookIntoResult,
  CreditRegistrationAttentionItem,
} from "@/generated/api/types.generated"

import EmailRecipientsTable from "../admin/EmailRecipientsTable"
import LookIntoDialog from "../admin/LookIntoDialog"

expect.extend(toHaveNoViolations)

jest.mock("react-i18next", () => {
  const en: Record<string, string> = {
    ...jest.requireActual("@/shared-module/common/locales/en/main-frontend.json"),
    ...jest.requireActual("@/shared-module/common/locales/en/credit-registration.json"),
    ...Object.fromEntries(
      Object.entries(
        jest.requireActual("@/shared-module/common/locales/en/shared-module.json") as Record<
          string,
          unknown
        >,
      ).flatMap(([group, entries]) =>
        typeof entries === "object" && entries !== null
          ? Object.entries(entries).map(([key, value]) => [`${group}.${key}`, value])
          : [[group, entries]],
      ),
    ),
  }
  const t = (key: string, options: Record<string, string | number> = {}) => {
    const count = options.count
    const pluralKey =
      typeof count === "number" ? `${key}_${new Intl.PluralRules("en").select(count)}` : null
    const template = (pluralKey && en[pluralKey]) ?? en[key] ?? key
    return template.replaceAll(/\{\{(\w+)\}\}/g, (_match, name: string) => String(options[name]))
  }
  return {
    useTranslation: () => ({
      t,
      i18n: { language: "en", changeLanguage: () => Promise.resolve() },
    }),
    Trans: ({ i18nKey }: { i18nKey: string }) => i18nKey,
  }
})

const mockLinkingCandidates = jest.fn<Promise<AdminLinkingCandidates>, [unknown]>()
const mockLookInto = jest.fn<Promise<AdminLookIntoResult>, [unknown]>()
jest.mock("@/generated/api/sdk.generated", () => ({
  getCreditRegistrationLinkingCandidates: (options: unknown) => mockLinkingCandidates(options),
  adminLookIntoCreditRegistration: (options: unknown) => mockLookInto(options),
  getSisuCodeSetup: () => Promise.resolve({ versions: [] }),
  getCreditRegistrationEarlierEntries: () => Promise.resolve([]),
  getCreditRegistrationEarlierReasons: () => Promise.resolve([]),
}))

const STUDENT_NUMBER = "014752360"

const candidate: AdminLinkingCandidate = {
  student_number: STUDENT_NUMBER,
  sisu_person_id: "hy-hlo-1",
  first_names: "Maija",
  last_name: "Meikäläinen",
  email: "maija.meikalainen@example.com",
  enrolled_before_account_linking: false,
  linking_emails_for_course: 0,
  manual_sends: [],
  similarities: ["email", "first_name"],
  linked_account: null,
}

const item = {
  credit_registration_id: "registration-1",
  course_or_target_id: "course-1",
  course_name: "Introduction to Data Analysis",
  uh_course_code: "AYTKT21018",
  email: "maija.meikalainen@example.com",
  first_name: "Maija",
  last_name: "Meikäläinen",
  pressed_at: "2026-12-08T08:14:02Z",
  selected_enrolment_realisation_id: "hy-CUR-140212345",
  reasons: ["student_number_stuck"],
} as unknown as CreditRegistrationAttentionItem

const planned = (overrides: Partial<AdminLookIntoResult> = {}): AdminLookIntoResult => ({
  is_dry_run: true,
  emails: [],
  ...overrides,
})

const renderDialog = (onDone = jest.fn()) => {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  })
  render(
    <QueryClientProvider client={queryClient}>
      <LookIntoDialog item={item} isOpen onClose={jest.fn()} onDone={onDone} />
    </QueryClientProvider>,
  )
  return onDone
}

const nextButton = () => screen.getByRole("button", { name: "Next" })

beforeEach(() => {
  mockLinkingCandidates.mockReset()
  mockLookInto.mockReset()
  mockLinkingCandidates.mockResolvedValue({
    candidates: [candidate],
    course_code: "AYTKT21018",
    course_name: "Introduction to Data Analysis",
    course_or_target_id: "course-1",
    study_registry_unavailable: false,
    account_linking_since: null,
  })
})

describe("LookIntoDialog", () => {
  test("holds Next back with its reason beside it until a person is picked", async () => {
    renderDialog()
    await screen.findByText("Maija Meikäläinen")
    expect(nextButton()).toHaveAttribute("aria-disabled", "true")
    expect(
      screen.getByText("Pick a person or Nobody on the list is this student."),
    ).toBeInTheDocument()
    expect(nextButton()).toHaveAccessibleDescription(
      "Pick a person or Nobody on the list is this student.",
    )
  })

  test("sends the linking email to a person found on the list, after a dry run", async () => {
    mockLookInto.mockImplementation((options) => {
      const body = (options as { body: { dry_run?: boolean } }).body
      return Promise.resolve(
        planned({
          is_dry_run: Boolean(body.dry_run),
          emails: [{ kind: "linking_email", to: candidate.email ?? "", reveals: [] }],
        }),
      )
    })
    const onDone = renderDialog()

    fireEvent.click(await screen.findByRole("radio", { name: /Maija Meikäläinen/ }))
    fireEvent.click(nextButton())
    const recipients = await screen.findByRole("grid", { name: "Emails the action sends" })
    expect(within(recipients).getByText("Linking email")).toBeInTheDocument()
    expect(within(recipients).getByText("No other address")).toBeInTheDocument()
    expect(await axe(document.body)).toHaveNoViolations()
    expect(mockLookInto).toHaveBeenCalledWith(
      expect.objectContaining({
        body: {
          dry_run: true,
          outcome: { kind: "send_linking_email", student_number: STUDENT_NUMBER },
        },
      }),
    )

    fireEvent.click(screen.getByRole("button", { name: "Send the linking email" }))
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("Sent the linking email."))
    expect(mockLookInto).toHaveBeenLastCalledWith(
      expect.objectContaining({
        body: { outcome: { kind: "send_linking_email", student_number: STUDENT_NUMBER } },
      }),
    )
  })

  test("marks a student not on the list as not enrolled, with the email on by default", async () => {
    mockLookInto.mockResolvedValue(
      planned({
        emails: [
          {
            kind: "not_enrolled",
            to: "maija.meikalainen@example.com",
            reveals: [{ kind: "course_name" }],
          },
        ],
      }),
    )
    renderDialog()

    fireEvent.click(await screen.findByRole("radio", { name: /Nobody on the list/ }))
    fireEvent.click(nextButton())
    expect(nextButton()).toHaveAttribute("aria-disabled", "true")
    expect(await axe(document.body)).toHaveNoViolations()
    fireEvent.click(screen.getByRole("radio", { name: /^Not enrolled/ }))
    fireEvent.click(nextButton())

    expect(await screen.findByRole("checkbox", { name: "Email the student" })).toBeChecked()
    const recipients = await screen.findByRole("grid", { name: "Emails the action sends" })
    expect(within(recipients).getByText("Not enrolled in Sisu")).toBeInTheDocument()
    expect(within(recipients).getByText("Course name")).toBeInTheDocument()
    expect(mockLookInto).toHaveBeenCalledWith(
      expect.objectContaining({
        body: {
          dry_run: true,
          outcome: { kind: "not_enrolled", email_student: true, message: null },
        },
      }),
    )
    expect(
      screen.getByRole("button", { name: "Mark as not enrolled in Sisu" }),
    ).not.toHaveAttribute("aria-disabled")
  })

  test("asks for a note before saving one when the admin is unsure", async () => {
    renderDialog()
    fireEvent.click(await screen.findByRole("radio", { name: /Nobody on the list/ }))
    fireEvent.click(nextButton())
    fireEvent.click(screen.getByRole("radio", { name: /^Unsure/ }))
    fireEvent.click(nextButton())

    expect(screen.getByRole("button", { name: "Save a note" })).toHaveAttribute(
      "aria-disabled",
      "true",
    )
    expect(screen.getByText("Write a note to save it.")).toBeInTheDocument()
    expect(mockLookInto).not.toHaveBeenCalled()
  })

  test("has no accessibility violations on the first step", async () => {
    renderDialog()
    await screen.findByText("Maija Meikäläinen")
    expect(await axe(document.body)).toHaveNoViolations()
  })
})

describe("EmailRecipientsTable", () => {
  test("lists each email with its full address and what it reveals", async () => {
    const { container } = render(
      <EmailRecipientsTable
        emails={[
          {
            kind: "old_account_sisu_address",
            to: "m.meikalainen@example.com",
            reveals: [
              { kind: "course_name" },
              { kind: "old_address_in_full" },
              { kind: "new_address_masked", masked: "m*****n@example.com" },
            ],
          },
          {
            kind: "old_account_unconfirmed",
            to: "maija.meikalainen@example.com",
            reveals: [{ kind: "old_address_masked", masked: "m*****n@example.com" }],
          },
        ]}
      />,
    )
    const rows = screen.getAllByRole("row")
    expect(
      within(rows[1] as HTMLElement).getByText("Instructions for the Sisu address"),
    ).toBeVisible()
    expect(
      within(rows[1] as HTMLElement).getByText(
        "Course name, old address in full, new address masked: m*****n@example.com",
      ),
    ).toBeVisible()
    expect(rows[2]).toHaveTextContent("maija.meikalainen@example.com")
    expect(rows[2]).toHaveTextContent("Old address masked: m*****n@example.com")
    expect(await axe(container)).toHaveNoViolations()
  })
})
