"use client"

import { css } from "@emotion/css"
import React from "react"

import type { SeparatorAttributes } from "@/../types/GutenbergBlockAttributes"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"

import type { BlockRendererProps } from "../.."

interface ExtraAttributes {
  className?: string
}

const SeparatorBlock: React.FC<
  React.PropsWithChildren<BlockRendererProps<SeparatorAttributes & ExtraAttributes>>
> = ({ data }) => {
  const { className } = data.attributes
  return (
    <div>
      <hr
        className={css`
          ${
            (!className || className === "is-style-default") &&
            "width: 6.25rem; text-align: center;" /* Is not style-wide or dots */
          }
          ${
            className &&
            className.includes("is-style-dots") &&
            `
            border: none;
            background: none !important;
            font-size: 1.5rem;
            text-align: center;
            ::before {
              content: "";
              display: block;
              width: 7.3125rem;
              height: 1lh;
              margin: 0 auto;
              background: radial-gradient(circle, currentColor 0.09rem, transparent 0.11rem)
                0 0 / 2.4375rem 100% repeat-x;
            }`
          }
        `}
      />
    </div>
  )
}

export default withErrorBoundary(SeparatorBlock)
