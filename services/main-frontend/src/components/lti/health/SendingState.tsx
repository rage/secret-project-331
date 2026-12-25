"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { formatZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import type { LtiSendingPause } from "@/generated/api/types.generated"
import { Badge } from "@/shared-module/components"

/** Whether sending scores to a platform is paused because it keeps failing. Without a pause, the scores
 * may still fail: only the connection check tells. */
const SendingState: React.FC<{ pause: LtiSendingPause | null | undefined }> = ({ pause }) => {
  const { t } = useTranslation(LTI_NS)
  if (!pause) {
    return <Badge tone="neutral">{t("health-sending-not-paused")}</Badge>
  }
  const until = new Date(pause.paused_until)
  const isOver = until.getTime() <= Date.now()
  return (
    <>
      <Badge tone={isOver ? "warning" : "danger"}>
        {isOver ? t("health-sending-trying") : t("health-sending-paused")}
      </Badge>
      {!isOver && (
        <div>{t("health-sending-paused-until", { time: formatZonedTimestamp(until) })}</div>
      )}
      {pause.failing_since && (
        <div>
          {t("health-sending-failing-since", {
            time: formatZonedTimestamp(new Date(pause.failing_since)),
            failures: pause.consecutive_failures,
          })}
        </div>
      )}
    </>
  )
}

export default SendingState
