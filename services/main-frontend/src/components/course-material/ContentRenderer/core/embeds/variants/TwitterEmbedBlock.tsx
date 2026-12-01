"use client"

import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import type { EmbedAttributes } from "@/../types/GutenbergBlockAttributes"
import { ErrorNotice } from "@/shared-module/components"
import { httpsUrlOnDomainsOrNull } from "@/utils/httpsUrl"

const TWEET_DOMAINS = ["twitter.com", "x.com"]
const TWEET_EMBED_PAGE = "https://platform.twitter.com/embed/Tweet.html"

/** The numeric id after `/status/` in a tweet link such as `https://x.com/user/status/20`. */
const tweetIdOrNull = (url: string | undefined): string | null => {
  const segments = httpsUrlOnDomainsOrNull(url, TWEET_DOMAINS)?.pathname.split("/") ?? []
  const id = segments[segments.indexOf("status") + 1]
  return segments.includes("status") && id && /^\d+$/.test(id) ? id : null
}

export const TwitterEmbedBlock: React.FC<React.PropsWithChildren<EmbedAttributes>> = (props) => {
  const { t } = useTranslation()
  const tweetId = tweetIdOrNull(props.url)
  if (!tweetId) {
    return (
      <ErrorNotice
        error={t("could-not-fetch-embed", {
          provider: props.providerNameSlug,
          url: props.url ?? "undefined",
        })}
      />
    )
  }

  return (
    <iframe
      src={`${TWEET_EMBED_PAGE}?${new URLSearchParams({ id: tweetId, dnt: "true" })}`}
      // oxlint-disable-next-line i18next/no-literal-string
      title={"Twitter"}
      // Cross-origin, so allow-same-origin grants Twitter's own origin, never the course site's.
      // oxlint-disable-next-line react/iframe-missing-sandbox
      sandbox="allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox"
      frameBorder="0"
      className={css`
        display: block;
        width: 602px;
        height: 737px;
        margin: 1rem auto;
      `}
    />
  )
}
