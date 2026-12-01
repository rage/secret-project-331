"use client"

import { useTranslation } from "react-i18next"

import { ErrorNotice } from "@/shared-module/components"

interface EmbedFetchErrorProps {
  providerNameSlug: string | undefined
  url: string | undefined
}

/** Shown in place of an embed whose link is not allowed or whose content could not be loaded. */
export const EmbedFetchError: React.FC<EmbedFetchErrorProps> = ({ providerNameSlug, url }) => {
  const { t } = useTranslation()
  return (
    <ErrorNotice
      error={
        url
          ? t("could-not-fetch-embed", { provider: providerNameSlug, url })
          : t("error-cannot-render-dynamic-content-missing-url")
      }
    />
  )
}
