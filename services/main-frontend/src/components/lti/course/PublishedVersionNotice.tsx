"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { Infobox, TONE } from "@/shared-module/components"
import { formatConjunctionList } from "@/utils/listFormat"

import usePublishedPlatformNames from "./usePublishedPlatformNames"

interface PublishedVersionNoticeProps {
  /** A course that the new language version will belong with. */
  courseId: string
}

const Notice: React.FC<{ platforms: string[] }> = ({ platforms }) => {
  const { t, i18n } = useTranslation(LTI_NS)
  const list = formatConjunctionList(i18n.language, platforms)
  return (
    <Infobox tone={TONE.WARNING} heading={t("publish-version-title", { platforms: list })}>
      {t("publish-version-description")}
    </Infobox>
  )
}

/** Tells which platforms a new language version will open from, because publishing covers all of them. */
const PublishedVersionNotice: React.FC<PublishedVersionNoticeProps> = ({ courseId }) => {
  const platforms = usePublishedPlatformNames(courseId)
  return platforms.length > 0 ? <Notice platforms={platforms} /> : null
}

export default PublishedVersionNotice
