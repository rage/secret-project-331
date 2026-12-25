"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS, NOT_ANNOUNCED } from "@/components/lti/constants"
import { checkLtiToolMutation } from "@/generated/api/@tanstack/react-query.generated"
import type { LtiEndpointCheck } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import {
  Badge,
  Button,
  DescriptionList,
  ErrorNotice,
  SectionCard,
} from "@/shared-module/components"

import { rowCss, stackCss, startCss } from "../styles"

const FAILURES = {
  unusable_address: "tool-health-unusable-address",
  no_answer: "tool-health-no-answer",
  http_status: "tool-health-http-status",
  too_large: "tool-health-too-large",
  not_a_key_set: "tool-health-not-a-key-set",
  no_keys: "tool-health-no-keys",
} as const satisfies Record<Exclude<LtiEndpointCheck["result"], "working">, string>

const EndpointResult: React.FC<{ check: LtiEndpointCheck }> = ({ check }) => {
  const { t } = useTranslation(LTI_NS)
  if (check.result === "working") {
    return <Badge tone="success">{t("tool-health-working")}</Badge>
  }
  return (
    <div className={rowCss}>
      <Badge tone="danger">{t("tool-health-failing")}</Badge>
      <span>
        {t(FAILURES[check.result], {
          status: check.result === "http_status" ? check.status : undefined,
        })}
      </span>
    </div>
  )
}

/** Checks whether the addresses of an external tool answer. Says nothing about whether a launch works. */
const ToolCheck: React.FC<{ toolId: string }> = ({ toolId }) => {
  const { t } = useTranslation(LTI_NS)
  const check = useToastMutationOptions(checkLtiToolMutation(), { notify: false })

  return (
    <SectionCard title={t("tool-health-title")}>
      <div className={stackCss}>
        <p>{t("tool-health-description")}</p>
        <Button
          variant="secondary"
          size="medium"
          className={startCss}
          disabled={check.isPending}
          onClick={() => check.mutate({ path: { id: toolId } })}
        >
          {check.isPending ? t("common-checking") : t("tool-health-check")}
        </Button>
        <div role="status">
          {check.isError && (
            <ErrorNotice
              error={check.error}
              context={t("tool-health-check-error")}
              density="compact"
              announce={NOT_ANNOUNCED}
            />
          )}
          {check.data && (
            <DescriptionList
              layout="stacked"
              items={[
                {
                  label: t("registration-login-url"),
                  value: <EndpointResult check={check.data.login_url} />,
                },
                ...(check.data.key_set
                  ? [
                      {
                        label: t("registration-jwks-url"),
                        value: <EndpointResult check={check.data.key_set} />,
                      },
                    ]
                  : []),
              ]}
            />
          )}
        </div>
      </div>
    </SectionCard>
  )
}

export default ToolCheck
