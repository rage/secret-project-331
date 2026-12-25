"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { ExerciseTaskGrading } from "@/generated/api/types.generated"
import { formatPoints } from "@/utils/completionThresholds"

import LtiToolComment from "./LtiToolComment"

/** What a teacher sees of an answer that was given and graded in an external tool. */
const LtiToolSubmission: React.FC<{ grading: ExerciseTaskGrading | null | undefined }> = ({
  grading,
}) => {
  const { t, i18n } = useTranslation(LTI_NS)
  const points = grading?.unscaled_score_given
  const maximum = grading?.unscaled_score_maximum
  return (
    <div
      className={css`
        padding: 1rem 0;
      `}
    >
      <p>{t("exercise-graded-in-tool")}</p>
      {typeof points === "number" && typeof maximum === "number" && (
        <p>
          {t("exercise-points-from-tool", {
            points: formatPoints(points, i18n.language),
            maximum: formatPoints(maximum, i18n.language),
          })}
        </p>
      )}
      {grading?.feedback_text && <LtiToolComment comment={grading.feedback_text} />}
    </div>
  )
}

export default LtiToolSubmission
