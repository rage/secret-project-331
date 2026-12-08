import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { CopyButton } from "@/shared-module/components/components/CopyButton"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"
import { PasteError, type PasteLink } from "@/util/paste"
import type { AnswerSaveStatus } from "@/util/sendBlocker"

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
  /** Until the latest answer is stored, a paste would miss it. */
  answerSaveStatus: AnswerSaveStatus
  createPaste: () => Promise<PasteLink>
  removePaste: (pasteId: string) => Promise<void>
}

/** Why the last attempt failed, as the host worded it; empty when it gave no reason. */
interface Failure {
  /** Which action failed, which decides the heading. */
  action: "create" | "remove"
  reason: string
  retryAfterSeconds: number | null
}

function failureOf(action: Failure["action"], error: unknown): Failure {
  return {
    action,
    reason: error instanceof Error ? error.message : "",
    retryAfterSeconds: error instanceof PasteError ? error.retryAfterSeconds : null,
  }
}

/**
 * "Need help?" for an answer that did not pass: makes a link the student can share with course
 * staff, and removes it again.
 */
const PasteHelp: React.FC<PasteHelpProps> = ({ answerSaveStatus, createPaste, removePaste }) => {
  const { t } = useTranslation()
  const isAnswerSaved = answerSaveStatus === "saved"
  const unsavedReason = t(answerSaveStatus === "failed" ? "paste-save-failed" : "paste-saving-code")
  const [isBusy, setIsBusy] = useState(false)
  const [link, setLink] = useState<PasteLink | null>(null)
  const [wasRemoved, setWasRemoved] = useState(false)
  const [failure, setFailure] = useState<Failure | null>(null)

  const create = async () => {
    if (!isAnswerSaved) {
      return
    }
    setIsBusy(true)
    setFailure(null)
    setWasRemoved(false)
    try {
      setLink(await createPaste())
    } catch (error) {
      // oxlint-disable-next-line i18next/no-literal-string -- action name
      setFailure(failureOf("create", error))
    } finally {
      setIsBusy(false)
    }
  }

  const remove = async () => {
    if (link === null) {
      return
    }
    setIsBusy(true)
    setFailure(null)
    try {
      await removePaste(link.pasteId)
      setLink(null)
      setWasRemoved(true)
    } catch (error) {
      // oxlint-disable-next-line i18next/no-literal-string -- action name
      setFailure(failureOf("remove", error))
    } finally {
      setIsBusy(false)
    }
  }

  return (
    <Disclosure className={rootCss} variant="plain" title={t("need-help")}>
      <div className={boxCss}>
        <p className={titleCss}>{t("paste-title")}</p>
        <p className={descriptionCss}>{t("paste-description")}</p>
        {wasRemoved && (
          <p role="status" className={descriptionCss}>
            {t("paste-link-removed")}
          </p>
        )}
        {link === null && (
          <Button
            variant="secondary"
            size="medium"
            isLoading={isBusy}
            loadingLabel={t("paste-creating-link")}
            disabledReason={isAnswerSaved ? undefined : unsavedReason}
            onPress={() => void create()}
          >
            {t("paste-create-link")}
          </Button>
        )}
        {!isAnswerSaved && link === null && <p className={stateHintCss}>{unsavedReason}</p>}
        {failure !== null && (
          // oxlint-disable-next-line i18next/no-literal-string -- tone name
          <Infobox tone="warning" announce className={linkRowCss}>
            <p className={infoboxParagraphCss}>
              {t(failure.action === "create" ? "paste-error" : "paste-remove-error")}
            </p>
            {failure.reason !== "" && <p className={infoboxParagraphCss}>{failure.reason}</p>}
            {failure.retryAfterSeconds !== null && (
              <p className={infoboxParagraphCss}>
                {t("paste-retry-after", { count: failure.retryAfterSeconds })}
              </p>
            )}
          </Infobox>
        )}
        {link !== null && (
          <div role="status">
            <p className={descriptionCss}>{t("paste-link-ready")}</p>
            <div className={linkRowCss}>
              <code className={linkCss} aria-label={t("paste-link-label")}>
                {link.url}
              </code>
              <CopyButton value={link.url} label={t("paste-copy-link")} />
              <Button
                variant="tertiary"
                size="medium"
                isLoading={isBusy}
                loadingLabel={t("paste-removing-link")}
                onPress={() => void remove()}
              >
                {t("paste-remove-link")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </Disclosure>
  )
}

export default PasteHelp
