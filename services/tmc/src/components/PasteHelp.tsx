import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { CopyButton } from "@/shared-module/components/components/CopyButton"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"

import { infoboxParagraphCss, stateHintCss } from "./AnswerBrowserExercise/styles"

const rootCss = css`
  margin-top: var(--space-4);
`

const boxCss = css`
  padding: 0 var(--space-1) var(--space-1);
`

const titleCss = css`
  margin: 0 0 var(--space-2);
  font-weight: 600;
`

const descriptionCss = css`
  margin: 0 0 var(--space-3);
`

const linkRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  margin-top: var(--space-3);
`

const linkCss = css`
  min-width: 0;
  padding: var(--space-1) var(--space-2);
  border: 1px solid var(--color-clear-400);
  border-radius: var(--control-radius);
  background: var(--color-clear-100);
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  overflow-wrap: anywhere;
`

export interface PasteHelpProps {
  /** Host file id of the answer to share; null while the answer is still being stored. */
  answerFileId: string | null
  createPaste: (files: string[]) => Promise<string>
}

/**
 * "Need help?" for an answer that did not pass: explains the paste link and creates it from the
 * stored answer, so the student can share the code with course staff.
 */
const PasteHelp: React.FC<PasteHelpProps> = ({ answerFileId, createPaste }) => {
  const { t } = useTranslation()
  const [isCreating, setIsCreating] = useState(false)
  const [url, setUrl] = useState<string | null>(null)
  /** Why the last attempt failed; empty when the host gave no reason. Null when none failed. */
  const [failureReason, setFailureReason] = useState<string | null>(null)

  const create = async () => {
    if (answerFileId === null) {
      return
    }
    setIsCreating(true)
    setFailureReason(null)
    try {
      setUrl(await createPaste([answerFileId]))
    } catch (error) {
      setFailureReason(error instanceof Error ? error.message : "")
    } finally {
      setIsCreating(false)
    }
  }

  return (
    <Disclosure className={rootCss} variant="plain" title={t("need-help")}>
      <div className={boxCss}>
        <p className={titleCss}>{t("paste-title")}</p>
        <p className={descriptionCss}>{t("paste-description")}</p>
        {url === null && (
          <Button
            variant="secondary"
            size="medium"
            isLoading={isCreating}
            loadingLabel={t("paste-creating-link")}
            disabledReason={answerFileId === null ? t("paste-saving-code") : undefined}
            onPress={() => void create()}
          >
            {t("paste-create-link")}
          </Button>
        )}
        {answerFileId === null && url === null && (
          <p className={stateHintCss}>{t("paste-saving-code")}</p>
        )}
        {failureReason !== null && (
          // oxlint-disable-next-line i18next/no-literal-string -- tone name
          <Infobox tone="warning" announce className={linkRowCss}>
            <p className={infoboxParagraphCss}>{t("paste-error")}</p>
            {failureReason !== "" && <p className={infoboxParagraphCss}>{failureReason}</p>}
          </Infobox>
        )}
        {url !== null && (
          <div role="status">
            <p className={descriptionCss}>{t("paste-link-ready")}</p>
            <div className={linkRowCss}>
              <code className={linkCss} aria-label={t("paste-link-label")}>
                {url}
              </code>
              <CopyButton value={url} label={t("paste-copy-link")} />
            </div>
          </div>
        )}
      </div>
    </Disclosure>
  )
}

export default PasteHelp
