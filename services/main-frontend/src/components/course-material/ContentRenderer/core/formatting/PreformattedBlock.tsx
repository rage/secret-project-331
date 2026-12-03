"use client"

import { css, cx } from "@emotion/css"
import { useState } from "react"
import { useTranslation } from "react-i18next"

import type { PreformattedAttributes } from "@/../types/GutenbergBlockAttributes"
import { monospaceFont } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { type ScrollOverflow, ScrollRegion } from "@/shared-module/components"
import { fontSizeMapper } from "@/styles/course-material/fontSizeMapper"
import { richTextToPlainText } from "@/utils/course-material/richTextToPlainText"
import { sanitizeCourseMaterialHtml } from "@/utils/course-material/sanitizeCourseMaterialHtml"

import type { BlockRendererProps } from "../.."

const MAX_LABEL_LINE_LENGTH = 60

const frameStyles = css`
  position: relative;
`

const scrollerStyles = css`
  overflow-x: auto;
  border: 1px solid var(--color-clear-400);
  border-radius: 4px;
  background-color: var(--color-clear-100);
`

const preStyles = css`
  margin: 0;
  min-width: 100%;
  width: max-content;
  padding: var(--space-4);
  font-family: ${monospaceFont};
  font-size: 16px;
  line-height: 1.75rem;
  color: var(--color-gray-500);
  white-space: pre;

  ${respondToOrLarger.xs} {
    padding: var(--space-4-5);
  }
`

const scrollHintStyles = css`
  position: absolute;
  top: 1px;
  right: 1px;
  bottom: 1px;
  width: 3rem;
  border-radius: 0 4px 4px 0;
  background: linear-gradient(to right, transparent, var(--color-clear-100));
  pointer-events: none;
`

const PreformattedBlock: React.FC<
  React.PropsWithChildren<BlockRendererProps<PreformattedAttributes>>
> = ({ data }) => {
  const { t } = useTranslation()
  const { content, fontSize } = data.attributes
  const [overflow, setOverflow] = useState<ScrollOverflow>({ start: false, end: false })

  // Names the box once it scrolls and becomes a tab stop; the first line tells several apart.
  const firstLine = richTextToPlainText(
    (content ?? "").split(/\n|<br\s*\/?>/i).find((line) => richTextToPlainText(line) !== "") ?? "",
  )
  const regionLabel = firstLine
    ? t("preformatted-text-starting-with", {
        firstLine:
          firstLine.length > MAX_LABEL_LINE_LENGTH
            ? `${firstLine.slice(0, MAX_LABEL_LINE_LENGTH)}…`
            : firstLine,
      })
    : t("preformatted-text")

  return (
    <div className={frameStyles}>
      <ScrollRegion className={scrollerStyles} label={regionLabel} onOverflowChange={setOverflow}>
        <pre
          className={cx(
            preStyles,
            fontSize &&
              css`
                font-size: ${fontSizeMapper(fontSize)};
              `,
          )}
          dangerouslySetInnerHTML={{ __html: sanitizeCourseMaterialHtml(content ?? "") }}
        />
      </ScrollRegion>
      {overflow.end && <div aria-hidden className={scrollHintStyles} />}
    </div>
  )
}

export default withErrorBoundary(PreformattedBlock)
