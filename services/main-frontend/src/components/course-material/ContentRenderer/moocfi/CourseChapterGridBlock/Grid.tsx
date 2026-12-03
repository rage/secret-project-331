"use client"

import { css } from "@emotion/css"

import type { ChapterWithStatus } from "@/generated/course-material-api/types.generated"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"

import type { ChapterCardStandings } from "./ChapterGridCard"
import StyledCard from "./StyledCard"

export interface GridProps {
  chapters: ChapterWithStatus[]
  courseSlug: string
  now: Date
  organizationSlug: string
  previewable: boolean
  standings: ChapterCardStandings
}

const Grid: React.FC<React.PropsWithChildren<GridProps>> = ({
  chapters,
  courseSlug,
  now,
  organizationSlug,
  previewable,
  standings,
}) => {
  return (
    <ul
      // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- Safari drops the implicit role with list-style: none
      role="list"
      className={css`
        list-style: none;
        padding: 0;
        margin: 0;

        @supports (display: grid) {
          display: grid;
          gap: 20px;
          max-width: 1075px;
          margin: 0 auto;
          grid-template-columns: 1fr;

          ${respondToOrLarger.md} {
            grid-template-columns: 1fr 1fr;
            gap: 40px;
          }
          ${respondToOrLarger.lg} {
            gap: 40px;
          }
        }
      `}
    >
      {chapters
        .toSorted((a, b) => a.chapter_number - b.chapter_number)
        .map((chapter) => (
          <li key={chapter.id}>
            <StyledCard
              chapter={chapter}
              courseSlug={courseSlug}
              now={now}
              organizationSlug={organizationSlug}
              previewable={previewable}
              standings={standings}
            />
          </li>
        ))}
    </ul>
  )
}

export default Grid
