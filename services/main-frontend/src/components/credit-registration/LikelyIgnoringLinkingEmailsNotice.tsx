"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React, { useContext } from "react"
import { Trans, useTranslation } from "react-i18next"

import { getMyLikelyIgnoringLinkingEmailsOptions } from "@/generated/api/@tanstack/react-query.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { Infobox, Link } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, TONE } from "./constants"

// Mounted on every page and rarely changes, so not refetched on each navigation.
const BANNER_STALE_TIME_MS = 5 * 60 * 1000
const BANNER_GC_TIME_MS = 10 * 60 * 1000

const wrapperCss = css`
  margin-bottom: var(--space-4);

  * + & {
    margin-top: var(--space-3);
  }
`

/**
 * Asks a signed-in student whose registrations wait on a fresh linking link to open the linking
 * email. Not dismissible, and never shows an address: the page it sits on may be seen by others.
 */
const LikelyIgnoringLinkingEmailsNotice: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const { signedIn } = useContext(LoginStateContext)
  const banner = useQuery({
    ...getMyLikelyIgnoringLinkingEmailsOptions(),
    enabled: signedIn === true,
    staleTime: BANNER_STALE_TIME_MS,
    gcTime: BANNER_GC_TIME_MS,
  }).data

  if (!banner) {
    return null
  }
  return (
    <div className={wrapperCss}>
      <Infobox tone={TONE.WARNING} heading={t("credit-registration-likely-ignoring-banner-title")}>
        <p>
          <Trans
            t={t}
            i18nKey="credit-registration-likely-ignoring-banner-body"
            components={{ strong: <strong /> }}
          />
        </p>
        <p>
          <Link href={banner.link_path} prefetch={false}>
            {banner.links_to_status_page
              ? t("credit-registration-likely-ignoring-banner-link-status")
              : t("credit-registration-likely-ignoring-banner-link-studies")}
          </Link>
        </p>
      </Infobox>
    </div>
  )
}

export default LikelyIgnoringLinkingEmailsNotice
