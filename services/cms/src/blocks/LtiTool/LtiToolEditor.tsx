"use client"

import { useBlockEditContext } from "@wordpress/block-editor"
import { createBlock } from "@wordpress/blocks"
import { useDispatch, useSelect } from "@wordpress/data"
import React, { useContext } from "react"

import LtiToolLinkPicker from "@/components/lti/LtiToolLinkPicker"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { useLtiTranslation } from "@/components/lti/useLtiTranslation"
import PageContext from "@/contexts/PageContext"
import type { BlockEditProps } from "@/utils/Gutenberg/types"
import { useTranslation } from "@/utils/useCmsTranslation"

import type { LtiToolBlockAttributes } from "."
import BlockPlaceholderWrapper from "../BlockPlaceholderWrapper"

const BLOCK_EDITOR_STORE = "core/block-editor"
const PLACEMENT_ON_CHAPTER_PAGE = "block"
const PLACEMENT_ON_TOP_LEVEL_PAGE = "course_link"

interface BlockPositionSelectors {
  getBlockIndex: (clientId: string) => number
  getBlockRootClientId: (clientId: string) => string | null
}

const LtiToolEditor: React.FC<React.PropsWithChildren<BlockEditProps<LtiToolBlockAttributes>>> = ({
  attributes,
  clientId,
  setAttributes,
}) => {
  const { t } = useLtiTranslation()
  const cms = useTranslation()
  const lti = useLtiEnabled()
  const page = useContext(PageContext)?.page
  const { name } = useBlockEditContext()
  const { insertBlocks } = useDispatch(BLOCK_EDITOR_STORE)
  const { getBlockIndex, getBlockRootClientId } = useSelect(
    (select) => select(BLOCK_EDITOR_STORE) as BlockPositionSelectors,
    [],
  )

  const insertAfterThis = (linkIds: string[]) =>
    insertBlocks(
      linkIds.map((resourceLinkId) => createBlock(name, { resourceLinkId })),
      getBlockIndex(clientId) + 1,
      getBlockRootClientId(clientId) ?? undefined,
      false,
    )

  if (!lti.isEnabled) {
    // Only shown differently: the block keeps its link and is saved as it was.
    return (
      <BlockPlaceholderWrapper
        title={lti.isLoading ? "" : cms.t("unsupported-block-placeholder")}
        explanation={lti.isLoading ? "" : cms.t("unsupported-block-placeholder-explanation")}
      />
    )
  }
  return (
    <BlockPlaceholderWrapper
      title={t("tool-block-title")}
      explanation={t("tool-block-explanation")}
    >
      {page?.course_id ? (
        <LtiToolLinkPicker
          courseId={page.course_id}
          placement={page.chapter_id ? PLACEMENT_ON_CHAPTER_PAGE : PLACEMENT_ON_TOP_LEVEL_PAGE}
          linkId={attributes.resourceLinkId ?? null}
          onLinkIdChange={(linkId) => setAttributes({ resourceLinkId: linkId ?? undefined })}
          onMoreLinks={insertAfterThis}
        />
      ) : (
        <p>{t("tool-block-only-in-courses")}</p>
      )}
    </BlockPlaceholderWrapper>
  )
}

export default LtiToolEditor
