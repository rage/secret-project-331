"use client"

import { css } from "@emotion/css"

import type { EmbedAttributes } from "@/../types/GutenbergBlockAttributes"
import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"
import { baseTheme } from "@/shared-module/common/styles/theme"
import { sanitizeCourseMaterialHtml } from "@/utils/course-material/sanitizeCourseMaterialHtml"
import { httpsUrlOnDomainsOrNull } from "@/utils/httpsUrl"

import { EmbedFetchError } from "../EmbedFetchError"

const THINGLINK = "thinglink"
const THINGLINK_DOMAINS = ["thinglink.com"]

export const ThingLinkEmbedBlock: React.FC<React.PropsWithChildren<EmbedAttributes>> = (props) => {
  const embedUrl = httpsUrlOnDomainsOrNull(props.url, THINGLINK_DOMAINS)
  if (!embedUrl) {
    return <EmbedFetchError providerNameSlug={props.providerNameSlug} url={props.url} />
  }

  return (
    <BreakFromCentered sidebar={false}>
      <figure
        className={css`
          width: 100%;
          max-width: 1000px;
          margin: 0 auto;
        `}
      >
        <iframe
          className={css`
            width: 100%;
            height: 630px;
            border: none;
            overflow: hidden;
          `}
          src={embedUrl.href}
          allow="fullscreen; autoplay 'none'"
          title={THINGLINK}
          // Cross-origin ThingLink embed; both flags are required and the frame runs under thinglink.com, not our origin.
          // oxlint-disable-next-line react/iframe-missing-sandbox
          sandbox="allow-scripts allow-same-origin allow-top-navigation-by-user-activation allow-popups allow-popups-to-escape-sandbox"
        ></iframe>

        <figcaption
          className={css`
            text-align: center;
            font-size: ${baseTheme.fontSizes[0]}px;
            margin-top: 0.5em;
            margin-bottom: 1em;
            color: ${baseTheme.colors.gray[500]};
          `}
        >
          {props.caption && (
            <div dangerouslySetInnerHTML={{ __html: sanitizeCourseMaterialHtml(props.caption) }} />
          )}
        </figcaption>
      </figure>
    </BreakFromCentered>
  )
}
