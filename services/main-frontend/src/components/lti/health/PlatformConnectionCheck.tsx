"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { formatZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS, NOT_ANNOUNCED } from "@/components/lti/constants"
import { rowCss, stackCss, startCss } from "@/components/lti/styles"
import { checkLtiPlatformConnectionMutation } from "@/generated/api/@tanstack/react-query.generated"
import type {
  LtiConnectionCheckOutcome,
  LtiSendingPause,
  LtiServiceCheck,
} from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageLtiServiceCallsRoute } from "@/shared-module/common/utils/ltiRoutes"
import {
  Badge,
  Button,
  DescriptionList,
  ErrorNotice,
  Link,
  Notice,
  SectionCard,
} from "@/shared-module/components"

import SendingState from "./SendingState"

const OUTCOMES = {
  works: { key: "health-check-works", tone: "success" },
  not_captured: { key: "health-check-not-captured", tone: "neutral" },
  not_offered: { key: "health-check-not-offered", tone: "neutral" },
  refused: { key: "health-check-refused", tone: "danger" },
  unavailable: { key: "health-check-unavailable", tone: "danger" },
  postponed: { key: "health-check-postponed", tone: "warning" },
  internal_error: { key: "health-check-internal-error", tone: "danger" },
} as const satisfies Record<LtiConnectionCheckOutcome, { key: string; tone: string }>

const CheckResult: React.FC<{ check: LtiServiceCheck }> = ({ check }) => {
  const { t } = useTranslation(LTI_NS)
  const { key, tone } = OUTCOMES[check.outcome]
  return (
    <div className={rowCss}>
      <Badge tone={tone}>{t(key)}</Badge>
      {check.error_message && <span>{check.error_message}</span>}
      {check.retry_at && (
        <span>
          {t("health-check-retry-at", { time: formatZonedTimestamp(new Date(check.retry_at)) })}
        </span>
      )}
    </div>
  )
}

interface Props {
  platformId: string
  pause: LtiSendingPause | null | undefined
  /** A check that works ends the pause. */
  onChecked: () => unknown
}

/** Tries the platform's services without changing anything there. */
const PlatformConnectionCheck: React.FC<Props> = ({ platformId, pause, onChecked }) => {
  const { t } = useTranslation(LTI_NS)
  const check = useToastMutationOptions(
    checkLtiPlatformConnectionMutation(),
    { notify: false },
    { onSuccess: onChecked },
  )
  const result = check.data

  return (
    <SectionCard title={t("health-check-title")}>
      <div className={stackCss}>
        <DescriptionList
          layout="stacked"
          items={[{ label: t("health-sending"), value: <SendingState pause={pause} /> }]}
        />
        <p>{t("health-check-description")}</p>
        <Button
          variant="secondary"
          size="medium"
          className={startCss}
          disabled={check.isPending}
          onClick={() => check.mutate({ path: { registration_id: platformId } })}
        >
          {check.isPending ? t("common-checking") : t("health-check")}
        </Button>
        <div role="status">
          {check.isError && (
            <ErrorNotice error={check.error} density="compact" announce={NOT_ANNOUNCED} />
          )}
          {result && !result.is_complete && (
            <Notice tone="info" title={t("health-check-incomplete")} />
          )}
          {result?.is_complete && (
            <DescriptionList
              layout="stacked"
              items={[
                {
                  label: t("diagnostics-service-token"),
                  value: <CheckResult check={result.token} />,
                },
                {
                  label: t("diagnostics-service-line-items"),
                  value: <CheckResult check={result.line_items} />,
                },
              ]}
            />
          )}
        </div>
        <Link href={manageLtiServiceCallsRoute(platformId)}>{t("health-check-log")}</Link>
      </div>
    </SectionCard>
  )
}

export default PlatformConnectionCheck
