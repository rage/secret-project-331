"use client"

import { css } from "@emotion/css"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import type { CreditRegistrationCourseStats } from "@/generated/api/types.generated"
import { Link } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET } from "../constants"
import ProblemList from "./ProblemList"
import { sisuHeadingCss } from "./sisuStyles"
import { courseSisuSetupHref } from "./sisuUrls"

const blockCss = css`
  display: grid;
  gap: var(--space-3);
  padding-top: var(--space-4);
  border-top: 1px solid var(--border-subtle);
`

/** A Courses tab row's open Sisu setup problems. Nothing when the code has none. */
const CourseSisuProblems: React.FC<{ module: CreditRegistrationCourseStats }> = ({ module }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const code = module.uh_course_code
  if (!code || module.sisu_setup_problems.length === 0) {
    return null
  }
  return (
    <section className={blockCss} aria-labelledby={headingId}>
      <h3 id={headingId} className={sisuHeadingCss}>
        {t("credit-registration-sisu-problems-in-setup", {
          count: module.sisu_setup_problems.length,
        })}
      </h3>
      <ProblemList
        labelledBy={headingId}
        showsAffects
        items={module.sisu_setup_problems.map((problem) => ({
          checkId: problem.check_id,
          spec: problem.spec,
          since: problem.first_seen_at,
        }))}
      />
      <span>
        <Link
          href={courseSisuSetupHref(module.course_or_target_id, code)}
          appearance={LINK_QUIET}
          prefetch={false}
        >
          {t("credit-registration-sisu-all-checks-for", { code })}
        </Link>
      </span>
    </section>
  )
}

export default CourseSisuProblems
