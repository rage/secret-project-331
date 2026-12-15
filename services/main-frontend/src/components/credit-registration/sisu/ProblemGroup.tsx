"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { SisuSetupProblem } from "@/generated/api/types.generated"
import { DescriptionList, Link, RelativeTime, StatusText } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET, TIME_DATE } from "../constants"
import { sisuCheckName } from "./sisuCopy"
import { LIST_ROW, STATUS_PROBLEM } from "./sisuDisplay"
import { courseSisuSetupHref } from "./sisuUrls"

const groupCss = css`
  display: grid;
  gap: var(--space-2);
  min-width: 0;
`

const problemLineCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-1) var(--space-3);
  font-weight: 500;
`

const countCss = css`
  color: var(--text-secondary);
  font-weight: 400;
`

const sentenceCss = css`
  margin: 0;
`

const bodyCss = css`
  margin-top: var(--space-2);
`

/** A Needs attention group of the registrations one Sisu setup problem holds up. */
const ProblemGroup: React.FC<{
  problem: SisuSetupProblem
  courseCode: string
  registrationCount: number
  /** Where the code's course page is; without it the sentence has no link. */
  courseOrTargetId: string | null
  children: React.ReactNode
}> = ({ problem, courseCode, registrationCount, courseOrTargetId, children }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <div className={groupCss}>
      <div className={problemLineCss}>
        <StatusText tone={STATUS_PROBLEM}>{sisuCheckName(t, problem.check_id)}</StatusText>
        <span className={countCss}>
          {t("credit-registration-sisu-registration-count", { count: registrationCount })}
        </span>
      </div>
      <p className={sentenceCss}>
        {t("credit-registration-admin-problem-sisu-course-setup", { code: courseCode })}{" "}
        {courseOrTargetId && (
          <Link
            href={courseSisuSetupHref(courseOrTargetId, courseCode, problem.check_id)}
            appearance={LINK_QUIET}
            prefetch={false}
          >
            {t("credit-registration-sisu-setup-for", { code: courseCode })}
          </Link>
        )}
      </p>
      <DescriptionList
        layout={LIST_ROW}
        items={[
          {
            label: t("credit-registration-sisu-column-since"),
            value: <RelativeTime at={problem.first_seen_at} absoluteTime={TIME_DATE} />,
          },
        ]}
      />
      <div className={bodyCss}>{children}</div>
    </div>
  )
}

export default ProblemGroup
