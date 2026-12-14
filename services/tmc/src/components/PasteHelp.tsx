import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { PasteLinkControls } from "@/hooks/usePasteLink"
import { Button } from "@/shared-module/components/components/Button"
import { CopyButton } from "@/shared-module/components/components/CopyButton"
import { Disclosure } from "@/shared-module/components/components/Disclosure"
import { Infobox } from "@/shared-module/components/components/Infobox"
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
  pasteLink: PasteLinkControls
  /** False where a new link would not match what is on screen; an existing link stays removable. */
  canCreate?: boolean
}

const UNSAVED_REASON_KEYS = {
  saving: "paste-saving-code",
  unchanged: "paste-edit-or-test-code",
  failed: "paste-save-failed",
  "load-failed": "paste-load-failed",
} as const satisfies Record<Exclude<AnswerSaveStatus, "saved">, string>

/**
 * "Need help?" for an answer that did not pass: makes a link the student can share with course
 * staff, and removes it again.
 */
const PasteHelp: React.FC<PasteHelpProps> = ({
  answerSaveStatus,
  pasteLink: { link, isBusy, wasRemoved, failure, create, remove },
  canCreate = true,
}) => {
  const { t } = useTranslation()
  const isAnswerSaved = answerSaveStatus === "saved"
  const unsavedReason = isAnswerSaved ? "" : t(UNSAVED_REASON_KEYS[answerSaveStatus])
  const showsCreate = canCreate && link === null

  return (
    <Disclosure
      className={rootCss}
      variant="plain"
      title={t("need-help")}
      defaultExpanded={link !== null}
    >
      <div className={boxCss}>
        <p className={titleCss}>{t("paste-title")}</p>
        <p className={descriptionCss}>{t("paste-description")}</p>
        {wasRemoved && (
          <p role="status" className={descriptionCss}>
            {t("paste-link-removed")}
          </p>
        )}
        {showsCreate && (
          <Button
            variant="secondary"
            size="medium"
            isLoading={isBusy}
            loadingLabel={t("paste-creating-link")}
            disabledReason={isAnswerSaved ? undefined : unsavedReason}
            onPress={() => {
              if (isAnswerSaved) {
                void create()
              }
            }}
          >
            {t("paste-create-link")}
          </Button>
        )}
        {!isAnswerSaved && showsCreate && <p className={stateHintCss}>{unsavedReason}</p>}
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
