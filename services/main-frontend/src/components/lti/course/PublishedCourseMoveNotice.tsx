"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { Infobox, TONE } from "@/shared-module/components"
import { formatConjunctionList } from "@/utils/listFormat"

import usePublishedPlatformNames from "./usePublishedPlatformNames"

interface PublishedCourseMoveNoticeProps {
  /** The course that moves. It must be published to a platform. */
  courseId: string
  name: string
}

/** Warns about links and scores on platforms, because a move carries no publication over. */
const PublishedCourseMoveNotice: React.FC<PublishedCourseMoveNoticeProps> = ({
  courseId,
  name,
}) => {
  const { t, i18n } = useTranslation(LTI_NS)
  const { isEnabled } = useLtiEnabled()
  const platforms = usePublishedPlatformNames(courseId)
  const list = formatConjunctionList(i18n.language, platforms)

  if (!isEnabled) {
    return null
  }
  return (
    <Infobox
      tone={TONE.WARNING}
      heading={
        platforms.length > 0
          ? t("publish-move-title", { name, platforms: list })
          : t("publish-move-title-no-names", { name })
      }
    >
      {t("publish-move-description")}
    </Infobox>
  )
}

export default PublishedCourseMoveNotice
