"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { MyCreditRegistrationNotice } from "@/generated/api/types.generated"
import { Infobox } from "@/shared-module/components"

import { TONE } from "./constants"
import { noticeContentFor } from "./noticeContent"

const contentCss = css`
  margin: 0;
  white-space: pre-line;
`

export interface RegistrationNoticesProps {
  notices: readonly MyCreditRegistrationNotice[]
}

/** Notices staff have put up in the database for the registration's status, e.g. a Sisu outage. */
export const RegistrationNotices: React.FC<RegistrationNoticesProps> = ({ notices }) => {
  const { i18n } = useTranslation()
  return (
    <>
      {notices.map((notice) => (
        <Infobox key={notice.id} tone={TONE.WARNING}>
          <p className={contentCss}>{noticeContentFor(notice, i18n.language)}</p>
        </Infobox>
      ))}
    </>
  )
}
