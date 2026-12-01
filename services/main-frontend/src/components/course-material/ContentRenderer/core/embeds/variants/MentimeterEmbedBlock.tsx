"use client"

import { css } from "@emotion/css"
import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"

import type { EmbedAttributes } from "@/../types/GutenbergBlockAttributes"
import { getCourseMaterialMentimeterOembed } from "@/generated/course-material-api/sdk.generated"
import type { CourseMaterialOEmbedResponse } from "@/generated/course-material-api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { LoadingRegion, ErrorNotice } from "@/shared-module/components"
import { sanitizeCourseMaterialHtml } from "@/utils/course-material/sanitizeCourseMaterialHtml"

export const MentimeterEmbedBlock: React.FC<React.PropsWithChildren<EmbedAttributes>> = (props) => {
  const [embedHtml, setEmbedHtml] = useState<string | undefined>(undefined)
  const [fetching, setFetching] = useState(true)
  const { t } = useTranslation()
  useEffect(() => {
    const fetchEmbed = async () => {
      try {
        if (props.url) {
          const response: CourseMaterialOEmbedResponse = await getCourseMaterialMentimeterOembed({
            query: {
              url: props.url,
            },
          })
          if (response.html) {
            setEmbedHtml(response.html)
          }
        }
      } catch {
        // Falls through to the error notice below.
      } finally {
        setFetching(false)
      }
    }
    fetchEmbed()
  })

  return (
    <>
      {fetching && <LoadingRegion />}
      {embedHtml && !fetching && (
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
      {!embedHtml && !fetching && (
        <ErrorNotice
          error={t("could-not-fetch-embed", {
            provider: props.providerNameSlug,
            url: props.url ?? "undefined",
          })}
        />
      )}
    </>
  )
}
