"use client"

import { css } from "@emotion/css"
import { partition } from "lodash"
import React from "react"
import { useTranslation } from "react-i18next"

import type { SisuSetupProblem } from "@/generated/api/types.generated"
import { Button, Infobox } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, TONE } from "../constants"
import {
  isFixableInModuleSettings,
  teacherSisuFix,
  teacherSisuProblemText,
} from "./teacherSisuCopy"

const bodyCss = css`
  display: grid;
  gap: var(--space-3);
  color: var(--text-primary);
`

const listCss = css`
  display: grid;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
`

const fixRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
`

/**
 * A module's Sisu setup problems on the teacher's Modules page: what each does to students, and for
 * one the teacher can fix in the module's settings, the button that opens them. Renders nothing
 * without a problem.
 */
const TeacherSisuSetupCallout: React.FC<{
  problems: readonly SisuSetupProblem[]
  onEdit: () => void
}> = ({ problems, onEdit }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (problems.length === 0) {
    return null
  }
  const [fixable, outOfReach] = partition(problems, isFixableInModuleSettings)
  return (
    <Infobox tone={TONE.WARNING}>
      <div className={bodyCss}>
        {outOfReach.length > 0 && (
          <ul className={listCss}>
            {outOfReach.map((problem) => (
              <li key={problem.check_id}>{teacherSisuProblemText(t, problem.check_id)}</li>
            ))}
          </ul>
        )}
        {fixable.map((problem) => {
          const { fix, action } = teacherSisuFix(t, problem.check_id)
          return (
            <div key={problem.check_id} className={fixRowCss}>
              <span>
                {teacherSisuProblemText(t, problem.check_id)} {fix}
              </span>
              <Button variant="secondary" size="small" type="button" onClick={onEdit}>
                {action}
              </Button>
            </div>
          )
        })}
      </div>
    </Infobox>
  )
}

export default TeacherSisuSetupCallout
