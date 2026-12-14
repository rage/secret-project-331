"use client"

import { css } from "@emotion/css"
import React, { useContext, useState } from "react"

import type { PartnersBlock } from "@/generated/api"
import dynamicImport from "@/shared-module/common/utils/dynamicImport"
import { Button, showToast, TOAST_TONE } from "@/shared-module/components"
import type { BlockInstance } from "@/utils/Gutenberg/types"
import { useTranslation } from "@/utils/useCmsTranslation"

import { allowedPartnerCoreBlocks } from "../../blocks/supportedGutenbergBlocks"
import CourseContext from "../../contexts/CourseContext"
import { mediaUploadBuilder } from "../../services/mediaUpload"
import { modifyBlocks } from "../../utils/Gutenberg/modifyBlocks"

interface PartnersBlockEditorProps {
  data: PartnersBlock
  handleSave: (updatedTemplate: unknown) => Promise<PartnersBlock>
}

const PartnersBlockGutenbergEditor = dynamicImport(() => import("./GutenbergEditor"))

const PartnersSectionEditor: React.FC<React.PropsWithChildren<PartnersBlockEditorProps>> = ({
  data,
  handleSave,
}) => {
  const courseId = useContext(CourseContext)?.courseId
  const { t } = useTranslation()
  const [content, setContent] = useState<BlockInstance[]>(
    modifyBlocks(
      (data.content ?? []) as BlockInstance[],
      allowedPartnerCoreBlocks,
    ) as BlockInstance[],
  )
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const handleOnSave = async () => {
    setSaving(true)
    try {
      const res = await handleSave(content)
      setContent(res.content as BlockInstance[])
      setError(null)
      showToast({ tone: TOAST_TONE.SUCCESS, title: t("content-saved-successfully") })
    } catch (e: unknown) {
      if (!(e instanceof Error)) {
        throw e
      }
      setError(e.toString())
    } finally {
      setSaving(false)
    }
  }

  return (
    <>
      <div className="editor__component">
        <div
          className={css`
            margin: 4rem 0 2.5rem 0;
          `}
        >
          {error && <pre>{error}</pre>}
          <Button variant="primary" size="medium" disabled={saving} onClick={handleOnSave}>
            {t("save")}
          </Button>
        </div>
      </div>

      {courseId && (
        <PartnersBlockGutenbergEditor
          content={content}
          onContentChange={setContent}
          allowedBlocks={allowedPartnerCoreBlocks}
          mediaUpload={mediaUploadBuilder({ courseId: courseId })}
          needToRunMigrationsAndValidations={false}
          setNeedToRunMigrationsAndValidations={() => {}}
        />
      )}
    </>
  )
}
export default PartnersSectionEditor
