"use client"

import { css, cx } from "@emotion/css"
import styled from "@emotion/styled"
import React from "react"

import CardSVG from "@/shared-module/common/img/cardNext.svg"
import { baseTheme, headingFont } from "@/shared-module/common/styles"
import { cardMaxWidth } from "@/shared-module/common/styles/constants"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { dateToString } from "@/shared-module/common/utils/time"

import type { CardExtraProps } from "."
import CardDeadlineOverlay, { cardTopBandStyle } from "./CardDeadlineOverlay"
import CardOpensText from "./CardOpensText"
import CardOpensTextOverlay from "./CardOpenTextOverlay"
import ChapterCardBadges from "./ChapterCardBadges"
import ChapterCardHeading, { chapterCardFrameCss, hoverFilterCss } from "./ChapterCardHeading"

export interface BackgroundProps {
  bg: string | undefined
}

export const BackgroundStyles = ({ bg }: BackgroundProps) => {
  const CARD_BACKGROUND_STYLES = `
    background-color: ${bg ? bg : "#fff"};
  `
  return CARD_BACKGROUND_STYLES
}
const StCardSvg = styled(CardSVG)`
  width: 40px;
  opacity: 0.8;
  color: #fff;
`

const SURFACE_CLASS = "chapter-card-surface"

/** The color sits on `::before`, behind the text, so the hover filter never touches the text. */
const CardContentWrapper = styled.div`
  display: flex;
  height: 100%;
  text-align: left;
  flex-direction: column;
  overflow-wrap: break-word;
  isolation: isolate;

  &::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    ${BackgroundStyles}
  }
`

const chapterNumberCss = css`
  display: block;
  font-family: ${headingFont};
  color: ${baseTheme.colors.clear[100]};
  font-size: clamp(16px, 1em, 20px);
  opacity: 0.9;
  font-weight: 500;
  line-height: 2.5em;
`

const chapterTitleCss = css`
  display: block;
  color: ${baseTheme.colors.clear[50]};
  font-weight: 500;
  line-height: 110%;
  font-size: 1.875rem;

  ${respondToOrLarger.lg} {
    font-size: clamp(28px, 2.7rem, 46px);
  }
`
// oxlint-disable-next-line typescript/no-explicit-any
export const StyledSVG = (Image: any) => {
  return (
    <Image
      className={css`
        position: absolute;
        z-index: -1;
        left: 50%;
        top: 50%;
        transform: translate(-50%, -50%);
      `}
    />
  )
}

export type CardProps = React.HTMLAttributes<HTMLDivElement> & CardExtraProps

const SimpleCard: React.FC<React.PropsWithChildren<CardProps>> = ({
  title,
  chapterNumber,
  open,
  date,
  time,
  bg,
  backgroundImage,
  url,
  allowedToPreview,
  deadline,
  exerciseDeadline,
  exerciseDeadlinesMultiple,
  badges,
}) => {
  const shouldLink = url && (open || allowedToPreview)
  const formattedDeadline = deadline ? dateToString(deadline) : null
  const formattedExerciseDeadline = exerciseDeadline ? dateToString(exerciseDeadline) : null
  const hasDeadlines = !!(formattedDeadline || formattedExerciseDeadline)

  const topBandsWrapperStyle = css`
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    z-index: 100;
    display: flex;
    flex-direction: column;
  `

  return (
    <div
      className={cx(
        chapterCardFrameCss,
        hoverFilterCss(`.${SURFACE_CLASS}::before`, "brightness(0.85) saturate(1.15)"),
        css`
          max-width: ${cardMaxWidth}rem;
          background: #48cfad;
          aspect-ratio: 1/1;
        `,
      )}
    >
      <CardContentWrapper bg={bg} className={SURFACE_CLASS}>
        {backgroundImage && StyledSVG(backgroundImage)}
        {hasDeadlines ? (
          <div className={topBandsWrapperStyle}>
            {!open && (
              <div className={cardTopBandStyle}>
                <CardOpensText open={open} date={date} time={time} />
              </div>
            )}
            <CardDeadlineOverlay
              formattedDeadline={formattedDeadline}
              formattedExerciseDeadline={formattedExerciseDeadline}
              exerciseDeadlinesMultiple={!!exerciseDeadlinesMultiple}
            />
          </div>
        ) : (
          <CardOpensTextOverlay open={open} date={date} time={time} />
        )}
        {open && (
          <div
            className={css`
              padding: 2rem;
              ${respondToOrLarger.lg} {
                padding: 3rem;
              }
            `}
          >
            <StCardSvg />
          </div>
        )}

        <div
          className={css`
            flex: 1;
          `}
        ></div>

        <div
          className={css`
            flex: 1 1 auto;
            padding: 2rem 2rem 3rem 2rem;
            ${respondToOrLarger.lg} {
              padding: 3rem 3rem 4rem 3rem;
            }
          `}
        >
          <div
            className={css`
              display: flex;
              flex-direction: column;
              height: 100%;
            `}
          >
            <div
              className={css`
                margin-top: auto;
              `}
            >
              <ChapterCardHeading
                chapterNumber={chapterNumber}
                title={title}
                url={shouldLink ? url : undefined}
                numberClassName={chapterNumberCss}
                titleClassName={chapterTitleCss}
              />
            </div>
          </div>
        </div>
      </CardContentWrapper>
      {badges && <ChapterCardBadges text={badges} />}
    </div>
  )
}

export default SimpleCard
