"use client"

import { css } from "@emotion/css"
import { useAtomValue } from "jotai"

import Centered from "@/shared-module/common/components/Centering/Centered"
import { Link } from "@/shared-module/components"
import { courseMaterialAtom } from "@/state/course-material"

import { useLtiReturnLink } from "../returnLink"

/** The way back to the platform the exam was opened from, once the learner's exam is over. */
const ExamReturnLink: React.FC = () => {
  const returnLink = useLtiReturnLink()
  const { examData } = useAtomValue(courseMaterialAtom)
  const tag = examData?.enrollment_data.tag
  const isOver =
    examData?.ended === true || tag === "StudentTimeUp" || tag === "StudentCanViewGrading"

  if (!returnLink || !isOver) {
    return null
  }
  return (
    <Centered variant="default">
      <div
        className={css`
          margin: var(--space-4) 0;
        `}
      >
        <Link href={returnLink.url} styledAsButton variant="primary" size="medium">
          {returnLink.label}
        </Link>
      </div>
    </Centered>
  )
}

export default ExamReturnLink
