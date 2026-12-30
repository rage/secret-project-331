"use client"

import { css } from "@emotion/css"
import React, { createContext, useContext } from "react"

import { baseTheme } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { colorsDiffer } from "@/shared-module/common/utils/color"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"

import type { BlockRendererProps } from ".."
import InnerBlocks from "../util/InnerBlocks"

interface AsideBlockProps {
  backgroundColor: string
  separatorColor: string
}

/** The background an aside is drawn on: the page, or the background of the aside around it. */
const SurfaceColorContext = createContext<string>(baseTheme.colors.clear[50])

const standsOutFrom = (surfaceColor: string, color: string | undefined) =>
  !!color && colorsDiffer(color, surfaceColor) === true

const AsideBLock: React.FC<React.PropsWithChildren<BlockRendererProps<AsideBlockProps>>> = (
  props,
) => {
  const surfaceColor = useContext(SurfaceColorContext)
  const { backgroundColor, separatorColor } = props.data.attributes
  const hasBackground = standsOutFrom(surfaceColor, backgroundColor)
  const hasSeparator = standsOutFrom(surfaceColor, separatorColor)
  const isMarked = hasBackground || hasSeparator

  return (
    <div
      className={css`
        ${
          isMarked
            ? `
            padding: 1rem;
            ${hasBackground ? `background: ${backgroundColor};` : ""}
            ${
              hasSeparator
                ? `border-top: 0.4rem solid ${separatorColor}; border-bottom: 0.4rem solid ${separatorColor};`
                : ""
            }
          `
            : `
            padding: 0.25rem 0 0.25rem 1.25rem;
            border-left: 4px solid ${baseTheme.colors.green[600]};
          `
        }

        ${respondToOrLarger.md} {
          padding: ${isMarked ? "1.5rem 2rem" : "0.25rem 0 0.25rem 1.5rem"};
        }

        /* Contain floated children (e.g. left-floated images) so they don't overflow past
        the bottom border when the adjacent text is short. */
        &::after {
          content: "";
          display: block;
          clear: both;
        }
      `}
    >
      <SurfaceColorContext.Provider value={hasBackground ? backgroundColor : surfaceColor}>
        <InnerBlocks parentBlockProps={props} dontAllowInnerBlocksToBeWiderThanParentBlock />
      </SurfaceColorContext.Provider>
    </div>
  )
}

export default withErrorBoundary(AsideBLock)
