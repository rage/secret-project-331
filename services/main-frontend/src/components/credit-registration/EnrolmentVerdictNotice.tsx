"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { MyEnrolmentVerdict } from "@/generated/api/types.generated"
import useShouldHideStuffFromSystemTestScreenshots from "@/shared-module/common/hooks/useShouldHideStuffForSystemTestScreenshots"
import { humanReadableDate, maskedTimestamp } from "@/shared-module/common/utils/time"
import { Infobox } from "@/shared-module/components"
import { formatConjunctionList } from "@/utils/listFormat"

import { CREDIT_REGISTRATION_NS, TONE } from "./constants"

/** A course whose enrollment our team checked by hand and did not find where it should be. */
export interface VerdictCourse {
  /** `null` when the course has no code; the notice then names none. */
  courseCode: string | null
  verdict: MyEnrolmentVerdict
}

const noticeCss = css`
  display: grid;
  gap: var(--space-2);

  > p {
    margin: 0;
  }
`

const messageHeadingCss = css`
  font-weight: 600;
`

// The team's message is shown exactly as written, line breaks included.
const messageCss = css`
  white-space: pre-wrap;
`

const latest = (verdicts: readonly VerdictCourse[]): string =>
  verdicts.reduce(
    (newest, { verdict }) => (verdict.checked_at > newest ? verdict.checked_at : newest),
    verdicts[0]?.verdict.checked_at ?? "",
  )

/** The verdicts a student is told about: a canceled registration says so in its own status. */
export const isNoticeVerdict = (verdict: MyEnrolmentVerdict | null | undefined): boolean =>
  verdict?.kind === "not_enrolled" || verdict?.kind === "wrong_course"

/**
 * Tells a student that a person checked Sisu by hand and found no enrollment, or one on the wrong
 * course, with the team's message. Goes above the enroll step, which shows its instructions again.
 *
 * Names only the codes in `verdicts`: a completion's other courses may be fine.
 */
export const EnrolmentVerdictNotice: React.FC<{ verdicts: readonly VerdictCourse[] }> = ({
  verdicts,
}) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const notEnrolled = verdicts.filter(({ verdict }) => verdict.kind === "not_enrolled")
  const wrongCourse = verdicts.filter(({ verdict }) => verdict.kind === "wrong_course")
  const codesOf = (group: readonly VerdictCourse[]) =>
    formatConjunctionList(
      i18n.language,
      group.flatMap(({ courseCode }) => (courseCode ? [courseCode] : [])),
    )
  const shouldHide = useShouldHideStuffFromSystemTestScreenshots()
  const dateOf = (group: readonly VerdictCourse[]) =>
    humanReadableDate(maskedTimestamp(latest(group), shouldHide), i18n.language) ?? ""
  const messages = [...new Set(verdicts.flatMap(({ verdict }) => verdict.message?.trim() || []))]
  const wrongCourses = [
    ...new Set(wrongCourse.flatMap(({ verdict }) => verdict.wrong_course?.trim() || [])),
  ]

  const teamMessage =
    messages.length > 0 ? (
      <>
        <p className={messageHeadingCss}>{t("credit-registration-message-from-our-team")}</p>
        {messages.map((message) => (
          <p key={message} className={messageCss}>
            {message}
          </p>
        ))}
      </>
    ) : null

  return (
    <>
      {notEnrolled.length > 0 && (
        <Infobox
          tone={TONE.WARNING}
          heading={t("credit-registration-verdict-not-enrolled-heading")}
        >
          <div className={noticeCss}>
            <p>
              {t("credit-registration-verdict-not-enrolled-body", {
                date: dateOf(notEnrolled),
                courseCode: codesOf(notEnrolled),
              })}
            </p>
            {wrongCourse.length === 0 ? teamMessage : null}
          </div>
        </Infobox>
      )}
      {wrongCourse.length > 0 && (
        <Infobox
          tone={TONE.WARNING}
          heading={t("credit-registration-verdict-wrong-course-heading")}
        >
          <div className={noticeCss}>
            <p>
              {t("credit-registration-verdict-wrong-course-body", {
                date: dateOf(wrongCourse),
                courseCode: codesOf(wrongCourse),
                wrongCourse: formatConjunctionList(i18n.language, wrongCourses),
              })}
            </p>
            {teamMessage}
          </div>
        </Infobox>
      )}
    </>
  )
}
