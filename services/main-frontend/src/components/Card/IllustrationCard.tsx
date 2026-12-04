"use client"

import { css, cx } from "@emotion/css"
import styled from "@emotion/styled"
import React from "react"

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
  backgroundImage?: string
}

export const BackgroundStyles = ({ bg }: BackgroundProps) => {
  const CARD_BACKGROUND_STYLES = `
    background-color: ${bg ? bg : "#fff"};
  `
  return CARD_BACKGROUND_STYLES
}

const CardContentWrapper = styled.div`
  display: flex;
  height: 100%;
  text-align: left;
  flex-direction: column;
  overflow: hidden;
  overflow-wrap: break-word;
  ${BackgroundStyles}
`

const PICTURE_CLASS = "chapter-card-picture"
const FRAME_PX = 10

const chapterNumberCss = css`
  position: relative;
  display: block;
  width: max-content;
  margin: calc(-1rem - 15px) 0 0.5rem;
  font-family: ${headingFont};
  font-weight: 500;
  color: ${baseTheme.colors.blue[600]};
  background: #edf1f4;
  border: 3px solid #fff;
  border-radius: 20px;
  font-size: 0.7rem;
  padding: 0.2rem 0.6rem 0.3rem 0.6rem;

  ${respondToOrLarger.md} {
    margin-top: calc(-1.6rem - 15px);
    font-size: 0.9rem;
  }
`

const chapterTitleCss = css`
  font-weight: 600;
  line-height: 1.2;
  color: ${baseTheme.colors.gray[700]};
  margin-top: 5px;
  font-size: clamp(26px, 2.2vw, 30px);
  opacity: 0.9;
  overflow: hidden;
  text-overflow: ellipsis;

  /* For multi-line truncation: */
  display: -webkit-box;
  -webkit-line-clamp: 3;
  /* stylelint-disable-next-line property-no-deprecated */
  -webkit-box-orient: vertical;
`

export type CardProps = React.HTMLAttributes<HTMLDivElement> & CardExtraProps

const IllustrationCard: React.FC<React.PropsWithChildren<CardProps>> = ({
  title,
  chapterNumber,
  bg,
  backgroundImage,
  open,
  date,
  time,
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
        hoverFilterCss(`.${PICTURE_CLASS}`, "brightness(0.92) saturate(1.25)"),
        css`
          max-width: ${cardMaxWidth}rem;
          background: #f2f2f2;
          aspect-ratio: 1/1;
          padding: ${FRAME_PX}px;
        `,
      )}
    >
      <CardContentWrapper bg={bg}>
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
        <div
          className={cx(
            PICTURE_CLASS,
            css`
              width: 100%;
              height: 23.163rem;
              ${
                backgroundImage &&
                `background-image: url(${backgroundImage});
              background-repeat: no-repeat;
              background-color: ${bg};
              background-position: center center;
              background-size: cover;
              `
              }
            `,
          )}
        ></div>
        <div
          className={css`
            flex: 1 1 auto;
            padding: 1rem;
            background: #fff;

            ${respondToOrLarger.md} {
              padding: 1.6rem 1.25rem;
            }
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
      </CardContentWrapper>
      {badges && (
        <ChapterCardBadges
          text={badges}
          className={css`
            top: calc(${FRAME_PX}px + 0.75rem);
            right: calc(${FRAME_PX}px + 0.75rem);
          `}
        />
      )}
    </div>
  )
}

export default IllustrationCard
