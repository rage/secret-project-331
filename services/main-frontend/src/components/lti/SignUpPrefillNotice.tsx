"use client"

import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import type { LtiSignUpPrefill } from "@/generated/api/types.generated"

import { LTI_NS } from "./constants"

/** Says where the filled-in values came from. The empty status is there first, so it is announced. */
const SignUpPrefillNotice: React.FC<{ prefill: LtiSignUpPrefill | undefined }> = ({ prefill }) => {
  const { t, ready } = useTranslation(LTI_NS)
  const hasValues = Boolean(prefill?.first_name || prefill?.last_name || prefill?.email)
  return (
    <div role="status">
      {prefill?.platform_name && hasValues && ready !== false && (
        <p
          className={css`
            margin: 0;
          `}
        >
          {t("signup-prefilled", { platform: prefill.platform_name })}
        </p>
      )}
    </div>
  )
}

export default SignUpPrefillNotice
