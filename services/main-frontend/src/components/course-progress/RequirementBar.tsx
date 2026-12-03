"use client"

import { css } from "@emotion/css"
import React from "react"

import { baseTheme } from "@/shared-module/common/styles"

export interface RequirementBarProps {
  given: number
  max: number
  required: number
  trackColor: string
  fillColor: string
}

const BAR_HEIGHT_PX = 6

/**
 * A thin bar of `given` out of `max` with a marker at `required`. Hidden from assistive technology,
 * so whatever renders it must say the same in text.
 */
const RequirementBar: React.FC<RequirementBarProps> = ({
  given,
  max,
  required,
  trackColor,
  fillColor,
}) => {
  const percentageOf = (value: number) =>
    max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0

  return (
    <div
      aria-hidden="true"
      className={css`
        position: relative;
        height: ${BAR_HEIGHT_PX}px;
        border-radius: ${BAR_HEIGHT_PX}px;
        background: ${trackColor};
      `}
    >
      <div
        className={css`
          height: 100%;
          border-radius: ${BAR_HEIGHT_PX}px;
          width: ${percentageOf(given)}%;
          background: ${fillColor};
        `}
      />
      <div
        className={css`
          position: absolute;
          top: -3px;
          bottom: -3px;
          left: ${percentageOf(required)}%;
          width: 3px;
          background: ${baseTheme.colors.gray[700]};
          border: 1px solid ${baseTheme.colors.clear[50]};
        `}
      />
    </div>
  )
}

export default RequirementBar
