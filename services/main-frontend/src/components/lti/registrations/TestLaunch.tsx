"use client"

import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiRegistrationState } from "@/generated/api/types.generated"
import { Button, Link } from "@/shared-module/components"

import { rowCss } from "../styles"

interface Props {
  url: string
  state: LtiRegistrationState
}

/** Opens the tool in a new window as a launch would. */
const TestLaunch: React.FC<Props> = ({ url, state }) => {
  const { t } = useTranslation(LTI_NS)

  return (
    <div className={rowCss}>
      {state !== "active" ? (
        <Button
          variant="secondary"
          size="medium"
          disabledReason={t("registration-test-launch-inactive")}
          disabledReasonDisplay="beside"
        >
          {t("registration-test-launch")}
        </Button>
      ) : (
        <>
          <Link
            href={url}
            target="_blank"
            rel="noopener"
            styledAsButton
            variant="secondary"
            size="medium"
          >
            {t("registration-test-launch")}
          </Link>
          <p>{t("registration-test-launch-help")}</p>
        </>
      )}
    </div>
  )
}

export default TestLaunch
