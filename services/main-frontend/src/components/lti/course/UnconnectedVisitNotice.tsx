"use client"

import { useAtomValue } from "jotai"
import { usePathname } from "next/navigation"
import { useTranslation } from "react-i18next"

import { Notice } from "@/shared-module/components"

import { LTI_NS } from "../constants"
import { IfLtiEnabled } from "../LtiGate"
import { coursePathOf, ltiUnconnectedVisitAtom } from "../unconnectedVisit"

/** For course material opened from a platform without an account: the platform gets no points. */
const UnconnectedVisitNotice: React.FC = () => {
  const visit = useAtomValue(ltiUnconnectedVisitAtom)
  const pathname = usePathname()
  if (!visit || visit.course_path !== coursePathOf(pathname)) {
    return null
  }
  return (
    <IfLtiEnabled>
      <NothingSentNotice platform={visit.platform_name} canConnect={visit.can_connect} />
    </IfLtiEnabled>
  )
}

/** Apart, so that other visits do not load the strings. */
const NothingSentNotice: React.FC<{ platform: string; canConnect: boolean }> = ({
  platform,
  canConnect,
}) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <Notice tone="info" title={t("read-anonymous-title", { platform })}>
      {canConnect && t("read-reopen-body", { platform })}
    </Notice>
  )
}

export default UnconnectedVisitNotice
