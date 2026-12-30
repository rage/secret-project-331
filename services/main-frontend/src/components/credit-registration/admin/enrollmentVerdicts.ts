import type { AdminCreditRegistrationAction } from "@/generated/api/types.generated"

/** Which verdict an admin records after checking Sisu by hand. */
export const VERDICT_KIND = {
  notEnrolled: "not_enrolled",
  wrongCourse: "wrong_course",
} as const

/** One of `VERDICT_KIND`. */
export type EnrollmentVerdictKind = (typeof VERDICT_KIND)[keyof typeof VERDICT_KIND]

/** The fields an enrollment verdict is recorded with. */
export interface VerdictMessageValues {
  emailStudent: boolean
  message: string
  wrongCourse: string
}

/** A verdict's message to the student as sent: trimmed, and blank as none. */
export const verdictMessage = (message: string): string | null => message.trim() || null

/** The hand action that records `kind`; an empty message is no message. */
export const verdictAction = (
  kind: EnrollmentVerdictKind,
  fields: VerdictMessageValues,
): AdminCreditRegistrationAction => {
  const message = verdictMessage(fields.message)
  return kind === VERDICT_KIND.notEnrolled
    ? { kind: "mark_not_enrolled", email_student: fields.emailStudent, message }
    : {
        kind: "mark_wrong_course",
        email_student: fields.emailStudent,
        message,
        wrong_course: fields.wrongCourse.trim(),
      }
}
