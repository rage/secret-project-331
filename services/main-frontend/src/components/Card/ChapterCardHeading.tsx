"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { LINK_INHERIT } from "@/components/credit-registration/constants"
import { baseTheme } from "@/shared-module/common/styles"
import { Link } from "@/shared-module/components"

const NUMBER_SEPARATOR = ":"
const DARK = baseTheme.colors.gray[800]
const WHITE = baseTheme.colors.clear[50]

export interface ChapterCardHeadingProps {
  chapterNumber: number
  title: string
  /** Without it the title is plain text. */
  url?: string | undefined
  numberClassName: string
  titleClassName: string
}

/**
 * A chapter card's heading, "Chapter 2: Variables and types", linked as a whole. The
 * link's `::after` covers the whole card, so the card needs `chapterCardFrameCss` around it.
 */
const ChapterCardHeading: React.FC<ChapterCardHeadingProps> = ({
  chapterNumber,
  title,
  url,
  numberClassName,
  titleClassName,
}) => {
  const { t } = useTranslation()
  const content = (
    <>
      <span className={numberClassName}>
        {t("chapter-chapter-number", { number: chapterNumber })}
        <span className={separatorCss}>{NUMBER_SEPARATOR}</span>
      </span>{" "}
      <span className={titleClassName}>{title}</span>
    </>
  )
  return (
    <h3 className={headingCss}>
      {url ? (
        <Link
          href={url}
          appearance={LINK_INHERIT}
          className={stretchedLinkCss}
          data-testid={`chapter-link-${chapterNumber}`}
        >
          {content}
        </Link>
      ) : (
        content
      )}
    </h3>
  )
}

export default ChapterCardHeading

const headingCss = css`
  margin: 0;
  font: inherit;
  color: inherit;
`

// Transparent rather than visually hidden: an absolutely positioned colon is read with a space
// before it, "Chapter 2 : Variables and types".
const separatorCss = css`
  display: inline;
  opacity: 0;
`

const stretchedLinkCss = css`
  color: inherit;
  text-decoration: none;

  &::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 100;
  }

  @supports selector(:has(*)) {
    &:focus-visible {
      outline: none;
    }
  }
`

const ACTIVE_LINK = "&:has(a:hover), &:has(a:focus-visible)"

/**
 * The positioned frame of a chapter card. Its title link's focus draws the ring around the whole
 * card, and `hoverFilterCss` layers react to the link alone, so hovering a badge changes nothing.
 */
export const chapterCardFrameCss = css`
  position: relative;
  border-radius: 1px;

  &:has(a:focus-visible) {
    outline: 3px solid ${DARK};
    outline-offset: 3px;
    box-shadow:
      0 0 0 3px ${WHITE},
      0 0 0 8px ${WHITE};
  }

  @supports not selector(:has(*)) {
    a:focus-visible {
      outline: 3px solid currentColor;
      outline-offset: 3px;
    }
  }

  @media (forced-colors: active) {
    border: 1px solid CanvasText;

    &:has(a:hover) {
      border-color: Highlight;
    }

    &:has(a:focus-visible) {
      outline-color: Highlight;
    }
  }
`

/**
 * Deepens a card's background layer while its title link is hovered or focused. The filter goes
 * on a layer behind the text, never on the frame: a filtered frame would dim the badges and become
 * a stacking context that traps their tips under the next card.
 */
export const hoverFilterCss = (layerSelector: string, filter: string) => css`
  ${layerSelector} {
    transition: filter 0.18s ease-out;

    @media (prefers-reduced-motion: reduce) {
      transition: none;
    }
  }

  ${ACTIVE_LINK} {
    ${layerSelector} {
      filter: ${filter};
    }
  }

  @supports not selector(:has(*)) {
    &:hover ${layerSelector} {
      filter: ${filter};
    }
  }

  @media (forced-colors: active) {
    ${layerSelector} {
      filter: none !important;
    }
  }
`
