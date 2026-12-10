"use client"

import { css } from "@emotion/css"

import BreakFromCentered from "@/shared-module/common/components/Centering/BreakFromCentered"

import type { BlockRendererProps } from ".."

export interface IframeAttributes {
  url: string | undefined
  heightPx: number | undefined
  widthPx: number | undefined
}

const IFRAME = "iframe"

export const IframeBlock: React.FC<BlockRendererProps<IframeAttributes>> = (props) => {
  if (!props.data.attributes.url) {
    return null
  }

  const { heightPx, widthPx } = props.data.attributes

  return (
    <BreakFromCentered sidebar={false}>
      <figure
        className={css`
          width: 100%;
          max-width: ${widthPx ?? 1000}px;
          margin: 0 auto;
        `}
      >
        <iframe
          className={css`
            width: 100%;
            height: ${heightPx ?? 630}px;
            border: none;
            overflow: hidden;
          `}
          src={props.data.attributes.url}
          allow="fullscreen; autoplay 'none'"
          title={IFRAME}
          // Embeds arbitrary third-party course content; both flags are required and the frame runs under the embedded origin.
          // oxlint-disable-next-line react/iframe-missing-sandbox
          sandbox="allow-scripts allow-same-origin allow-top-navigation-by-user-activation allow-popups allow-popups-to-escape-sandbox"
        ></iframe>
      </figure>
    </BreakFromCentered>
  )
}
