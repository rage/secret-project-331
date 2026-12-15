"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type { MyCreditRegistration } from "@/generated/api/types.generated"

import { EnrolmentVerdictNotice } from "../EnrolmentVerdictNotice"
import { StudentRegistrationExplanation } from "../StudentRegistrationExplanation"

expect.extend(toHaveNoViolations)

// Resolves the real English strings, so assertions read as the student would.
jest.mock("react-i18next", () => {
  const en: Record<string, string> = {
    ...jest.requireActual("@/shared-module/common/locales/en/main-frontend.json"),
    ...jest.requireActual("@/shared-module/common/locales/en/credit-registration.json"),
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

jest.mock("../useIsAccountLinkingEnabled", () => ({ useIsAccountLinkingEnabled: () => true }))

const CHECKED_AT = "2026-12-10T10:00:00Z"

const registration = (overrides: Partial<MyCreditRegistration> = {}): MyCreditRegistration => ({
  id: "registration",
  course_id: "course",
  course_name: "Introduction to Programming",
  course_slug: "intro",
  course_module_id: "module",
  course_module_name: null,
  uh_course_code: "TKT10002",
  ects_credits: 5,
  completion_date: "2026-08-20T09:00:00Z",
  student_facing_status: "needs_student_number",
  registry_already_held_equal_or_better: false,
  status_is_moving: true,
  error_code: null,
  next_attempt_at: "2026-09-08T08:40:00Z",
  registered_at: null,
  sisu_attainment_id: null,
  student_number: null,
  grade_id: null,
  grade_scale_id: null,
  credits: null,
  attempt_number: 1,
  superseded: false,
  can_request_enrolment_recheck: false,
  enrolment_found: false,
  enrolment_checked_at: null,
  enrolment_realisation_name: null,
  submitted_at: null,
  is_processing_in_sisu: false,
  is_handled_another_way: false,
  is_student_number_on_other_account: false,
  enrolment_link: null,
  linking_email: null,
  notification_email: null,
  progress: null,
  ...overrides,
})

describe("the notice after a hand check of Sisu", () => {
  test("says the enrollment was not found, on which code and day, with the team's message", async () => {
    const { container } = render(
      <EnrolmentVerdictNotice
        verdicts={[
          {
            courseCode: "TKT10002",
            verdict: {
              kind: "not_enrolled",
              checked_at: CHECKED_AT,
              message: "Remember to confirm\nthe last step.",
            },
          },
        ]}
      />,
    )
    expect(screen.getByText("Your Sisu enrollment is not complete")).toBeInTheDocument()
    expect(
      screen.getByText(
        /checked Sisu by hand on December 10, 2026 and did not find a completed enrollment for you on TKT10002/,
      ),
    ).toBeInTheDocument()
    expect(screen.getByText("Message from our team")).toBeInTheDocument()
    expect(screen.getByText(/Remember to confirm/)).toHaveTextContent(
      "Remember to confirm the last step.",
    )
    expect(await axe(container)).toHaveNoViolations()
  })

  test("names the course enrolled on and the right code, and leaves out a missing message", async () => {
    const { container } = render(
      <EnrolmentVerdictNotice
        verdicts={[
          {
            courseCode: "TKT10002",
            verdict: { kind: "wrong_course", checked_at: CHECKED_AT, wrong_course: "TKT10003" },
          },
        ]}
      />,
    )
    expect(screen.getByText("Your Sisu enrollment is on the wrong course")).toBeInTheDocument()
    expect(
      screen.getByText(/found your enrollment on TKT10003, not on TKT10002/),
    ).toBeInTheDocument()
    expect(screen.queryByText("Message from our team")).not.toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("names only the codes the check found missing", () => {
    render(
      <EnrolmentVerdictNotice
        verdicts={[
          { courseCode: "TKT10002", verdict: { kind: "not_enrolled", checked_at: CHECKED_AT } },
          { courseCode: "TKT10003", verdict: { kind: "not_enrolled", checked_at: CHECKED_AT } },
        ]}
      />,
    )
    expect(screen.getByText(/on TKT10002 and TKT10003\./)).toBeInTheDocument()
  })
})

describe("what a student's registration says", () => {
  test("a registration canceled because the credits come another way says so, not to contact support", async () => {
    const { container } = render(
      <StudentRegistrationExplanation
        registration={registration({
          student_facing_status: "not_registering",
          is_handled_another_way: true,
        })}
      />,
    )
    expect(
      screen.getByText(
        "Your credits for this course are handled another way, so we canceled this registration.",
      ),
    ).toBeInTheDocument()
    expect(screen.queryByText(/contact support/i)).not.toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("a number on another account gets the generic notice", async () => {
    const { container } = render(
      <StudentRegistrationExplanation
        registration={registration({ is_student_number_on_other_account: true })}
      />,
    )
    expect(
      screen.getByText(
        "Your student number may be linked to another account. Check your email for the steps.",
      ),
    ).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })
})
