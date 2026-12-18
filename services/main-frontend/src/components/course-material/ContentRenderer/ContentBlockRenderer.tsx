"use client"

import { css, cx } from "@emotion/css"

import { useBlockIntersectionObserver } from "@/hooks/useBlockIntersectionObserver"
import { baseTheme } from "@/shared-module/common/styles"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import type { Block } from "@/types/courseMaterialBlock"
import { courseMaterialBlockClass } from "@/utils/course-material/constants"

import { blockToRendererMap } from "."
import DefaultBlock from "./DefaultBlock"

interface ContentBlockRendererProps {
  block: Block<unknown>
  isExam: boolean
  dontAllowBlockToBeWiderThanContainerWidth: boolean
  blockRendererOverrides: Record<string, unknown>
  highlightBlocks: string[]
  topRem: number
  bottomRem: number
}

const highlightedBlockStyles = css`
  outline: 2px solid ${baseTheme.colors.red[400]};
  outline-offset: 10px;
`
// Blocks own no outer margin: the gap above each one depends on it and the block before it (blockGapRem).
const blockMarginStyles = (topRem: number, bottomRem: number) => css`
  margin: ${topRem}rem 0 ${bottomRem}rem;
`
/** Used for rendering a single content block */
const ContentBlockRenderer: React.FC<ContentBlockRendererProps> = ({
  block,
  isExam,
  dontAllowBlockToBeWiderThanContainerWidth,
  blockRendererOverrides,
  highlightBlocks,
  topRem,
  bottomRem,
}) => {
  const ref = useBlockIntersectionObserver()

  const Component =
    blockRendererOverrides[block.name] ?? blockToRendererMap[block.name] ?? DefaultBlock

  const isHighlighted = highlightBlocks.includes(block.clientId)

  const wrapperClassName = cx(
    courseMaterialBlockClass,
    (isHighlighted && highlightedBlockStyles) ?? undefined,
    blockMarginStyles(topRem, bottomRem),
  )

  if (Component.dontRenderWrapperDivIllDoItMySelf === true) {
    return (
      <Component
        id={block.clientId}
        data={block}
        isExam={isExam}
        wrapperClassName={wrapperClassName}
        dontAllowBlockToBeWiderThanContainerWidth={dontAllowBlockToBeWiderThanContainerWidth}
      />
    )
  }

  return (
    <div ref={ref} id={block.clientId} className={wrapperClassName} data-block-name={block.name}>
      <Component
        id={block.clientId}
        data={block}
        isExam={isExam}
        wrapperClassName={wrapperClassName}
        dontAllowBlockToBeWiderThanContainerWidth={dontAllowBlockToBeWiderThanContainerWidth}
      />
    </div>
  )
}

export default withErrorBoundary(ContentBlockRenderer)
