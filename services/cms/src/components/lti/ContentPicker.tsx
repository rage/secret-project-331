"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"

import type { LtiAvailableTool, LtiToolPlacement } from "@/generated/api/types.generated"
import ToolFrame from "@/shared-module/common/components/lti/ToolFrame"
import { Button, Dialog } from "@/shared-module/components"

import { contentPickerUrl, parseReturnedContent, type ReturnedContent } from "./returnedContent"
import { useLtiTranslation } from "./useLtiTranslation"

const buttonCss = css`
  display: flex;
`

interface ContentPickerProps {
  tool: LtiAvailableTool
  placement: LtiToolPlacement
  acceptMultiple: boolean
  /** An existing link that gets the selected content. Without it, the content becomes new links. */
  linkId?: string
  onContent: (content: ReturnedContent) => void
}

/** Opens the tool's own content picker, if it has one. What is picked there comes back as links. */
const ContentPicker: React.FC<ContentPickerProps> = ({
  tool,
  placement,
  acceptMultiple,
  linkId,
  onContent,
}) => {
  const { t } = useLtiTranslation()
  const [isOpen, setIsOpen] = useState(false)
  if (!tool.content_picker_url) {
    return null
  }
  return (
    <>
      <p>{t(linkId ? "tool-block-replace-content-help" : "tool-block-select-content-help")}</p>
      {!acceptMultiple && <p>{t("tool-block-select-one")}</p>}
      <div className={buttonCss}>
        <Button variant="secondary" size="medium" onClick={() => setIsOpen(true)}>
          {t("tool-block-select-content")}
        </Button>
      </div>
      <Dialog
        open={isOpen}
        onClose={() => setIsOpen(false)}
        title={t("tool-block-select-content-from", { name: tool.name })}
        size="wide"
        isDismissable={false}
      >
        <ToolFrame
          url={contentPickerUrl(tool.content_picker_url, placement, acceptMultiple, linkId)}
          title={tool.name}
          origins={tool.tool_origins}
          allowMediaCapture={tool.allow_media_capture}
          onOwnMessage={(message) => {
            const content = parseReturnedContent(message)
            if (content) {
              setIsOpen(false)
              onContent(content)
            }
          }}
        />
      </Dialog>
    </>
  )
}

export default ContentPicker
