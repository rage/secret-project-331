"use client"

import { css } from "@emotion/css"
import React from "react"

import { baseTheme } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { contrastRatio } from "@/shared-module/common/utils/color"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"

import type { BlockRendererProps } from ".."
import InnerBlocks from "../util/InnerBlocks"

interface AsideBlockProps {
  backgroundColor: string
  separatorColor: string
}

const PAGE_BACKGROUND_COLOR = baseTheme.colors.clear[50]
const MIN_CONTRAST_AGAINST_PAGE = 1.05

const showsAgainstPage = (color: string | undefined) =>
  !!color && (contrastRatio(color, PAGE_BACKGROUND_COLOR) ?? 0) >= MIN_CONTRAST_AGAINST_PAGE

const AsideBLock: React.FC<React.PropsWithChildren<BlockRendererProps<AsideBlockProps>>> = (
  props,
) => {
  const { backgroundColor, separatorColor } = props.data.attributes
  const hasBackground = showsAgainstPage(backgroundColor)
  const hasSeparator = showsAgainstPage(separatorColor)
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
      <InnerBlocks parentBlockProps={props} dontAllowInnerBlocksToBeWiderThanParentBlock />
    </div>
  )
}

export default withErrorBoundary(AsideBLock)
