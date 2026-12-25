"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { baseTheme } from "@/shared-module/common/styles"

/** What the tool wrote about the learner's work, as plain text. */
const LtiToolComment: React.FC<{ comment: string }> = ({ comment }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <div
      className={css`
        margin: 1rem 0;
        padding: 0.75rem 1rem;
        background: ${baseTheme.colors.primary[100]};
        color: ${baseTheme.colors.gray[600]};
      `}
    >
      <div
        className={css`
          font-weight: 600;
          margin-bottom: 0.25rem;
        `}
      >
        {t("exercise-comment-from-tool")}
      </div>
      <div
        className={css`
          white-space: pre-wrap;
          overflow-wrap: anywhere;
        `}
      >
        {comment}
      </div>
    </div>
  )
}

export default LtiToolComment
