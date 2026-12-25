"use client"

import { css, cx } from "@emotion/css"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import type { LtiPlatformDetails } from "@/generated/api/types.generated"
import { DescriptionList } from "@/shared-module/components"

const linesCss = css`
  white-space: pre-wrap;
`

/** The body of the dialog that confirms a platform's activation: every value a launch would trust. */
const PlatformActivationDetails: React.FC<{ platform: LtiPlatformDetails }> = ({ platform }) => {
  const { t } = useTranslation(LTI_NS)
  const { registration, deployments } = platform
  const rows = [
    [t("registration-issuer"), registration.issuer],
    [t("registration-client-id"), registration.client_id],
    [t("registration-auth-url"), registration.auth_login_url],
    [t("registration-token-url"), registration.auth_token_url],
    [t("registration-jwks-url"), registration.jwks_url],
    [t("registration-public-key-pem"), registration.public_key_pem],
    [t("registration-assertion-audience"), registration.token_audience],
    [t("registration-extra-origins"), registration.extra_origins.join("\n")],
    [t("registration-deployments"), deployments.map((d) => d.deployment_id).join("\n")],
  ] as const

  return (
    <>
      <p>{t("registration-activate-check")}</p>
      <DescriptionList
        layout="stacked"
        items={rows.map(([label, value]) => ({
          label,
          value: value ? (
            <code className={cx(codeValueCss, linesCss)}>{value}</code>
          ) : (
            t("registration-no-values")
          ),
        }))}
      />
    </>
  )
}

export default PlatformActivationDetails
