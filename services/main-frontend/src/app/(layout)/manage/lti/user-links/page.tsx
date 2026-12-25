"use client"

import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import { stackCss } from "@/components/lti/styles"
import AccountLinkSearch from "@/components/lti/userLinks/AccountLinkSearch"

export default function LtiUserLinksPage() {
  const { t } = useTranslation(LTI_NS)

  return (
    <div className={stackCss}>
      <h1 className={pageTitleCss}>{t("user-links-admin-tab")}</h1>
      <AccountLinkSearch />
    </div>
  )
}
