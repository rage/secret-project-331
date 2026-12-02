"use client"

import { css } from "@emotion/css"
import { skipToken, useQuery } from "@tanstack/react-query"

import type { EmbedAttributes } from "@/../types/GutenbergBlockAttributes"
import { getCourseMaterialMentimeterOembed } from "@/generated/course-material-api/sdk.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { LoadingRegion } from "@/shared-module/components"
import { sanitizeCourseMaterialHtml } from "@/utils/course-material/sanitizeCourseMaterialHtml"

import { EmbedFetchError } from "../EmbedFetchError"

const MENTIMETER_OEMBED_QUERY_KEY = "courseMaterialMentimeterOembed"

export const MentimeterEmbedBlock: React.FC<React.PropsWithChildren<EmbedAttributes>> = (props) => {
  const url = props.url
  const oembed = useQuery({
    queryKey: [MENTIMETER_OEMBED_QUERY_KEY, url] as const,
    queryFn: url ? () => getCourseMaterialMentimeterOembed({ query: { url } }) : skipToken,
  })
  const embedHtml = oembed.data?.html

  return (
    <>
      {oembed.isLoading && <LoadingRegion />}
      {embedHtml && (
        <figure
          className={css`
            position: relative;
          `}
        >
          {/* This span is to remove an annoying 2px height from mentimeter. */}
          <span
            className={css`
              position: absolute;
              left: 0;
              top: 0;
              width: 100%;
              border-top: 2px solid white;
            `}
          >
            {/* oxlint-disable-next-line i18next/no-literal-string */}
            &nbsp;
          </span>
          <div
            className={css`
              iframe {
                display: block;
                width: 100%;
                margin-bottom: 2rem;
                border: 0;
              }
            `}
            dangerouslySetInnerHTML={{
              __html: sanitizeCourseMaterialHtml(embedHtml, {
                ALLOWED_TAGS: ["iframe"],
              }),
            }}
          ></div>
          <figcaption
            className={css`
              text-align: center;
              font-size: ${baseTheme.fontSizes[0]}px;
              margin-top: 0.5em;
              margin-bottom: 1em;
              color: ${baseTheme.colors.gray[500]};
            `}
            dangerouslySetInnerHTML={{ __html: sanitizeCourseMaterialHtml(props.caption ?? "") }}
          ></figcaption>
        </figure>
      )}
      {!embedHtml && !oembed.isLoading && (
        <EmbedFetchError providerNameSlug={props.providerNameSlug} url={props.url} />
      )}
    </>
  )
}
