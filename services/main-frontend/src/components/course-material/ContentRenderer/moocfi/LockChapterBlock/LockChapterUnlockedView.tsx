"use client"

import { css } from "@emotion/css"
import { Padlock } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { baseTheme, primaryFont } from "@/shared-module/common/styles"
import { Button, ErrorNotice } from "@/shared-module/components"

interface LockChapterUnlockedViewProps {
  /** `null` when marking the chapter as done asks for no points. An unmet one disables the button. */
  requirement: { isMet: boolean; text: string } | null
  pendingReviewCount: number
  onLock: () => void
  isLocking: boolean
  isLoadingPreview: boolean
  error: Error | null
  previewError: Error | null
}

const LockChapterUnlockedView: React.FC<LockChapterUnlockedViewProps> = ({
  requirement,
  pendingReviewCount,
  onLock,
  isLocking,
  isLoadingPreview,
  error,
  previewError,
}) => {
  const { t } = useTranslation()
  const paragraphCss = css`
    margin: 0;
    font-family: ${primaryFont};
    font-size: 0.9375rem;
    line-height: 1.6;
    color: ${baseTheme.colors.gray[600]};
  `

  return (
    <div
      className={css`
        background: ${baseTheme.colors.clear[100]};
        border: 1px solid ${baseTheme.colors.gray[300]};
        border-radius: 8px;
        padding: 2.5rem 2rem;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 1.5rem;
        text-align: center;
      `}
    >
      <div
        className={css`
          color: ${baseTheme.colors.blue[600]};
          display: flex;
          align-items: center;
          justify-content: center;
        `}
      >
        <Padlock size={48} />
      </div>
      <div
        className={css`
          display: flex;
          flex-direction: column;
          gap: 0.5rem;
          max-width: 500px;
        `}
      >
        <h3
          className={css`
            margin: 0;
            font-family: ${primaryFont};
            font-size: 1.25rem;
            font-weight: 600;
            color: ${baseTheme.colors.gray[700]};
          `}
        >
          {t("lock-chapter-title")}
        </h3>
        <p className={paragraphCss}>{t("lock-chapter-description")}</p>
        {requirement && <p className={paragraphCss}>{requirement.text}</p>}
        {pendingReviewCount > 0 && (
          <p className={paragraphCss}>
            {t("chapter-pending-reviews", { count: pendingReviewCount })}
          </p>
        )}
      </div>
      <div
        className={css`
          display: flex;
          flex-direction: column;
          align-items: center;
          gap: 1rem;
          width: 100%;
          max-width: 300px;
        `}
      >
        <Button
          variant="primary"
          size="large"
          onClick={onLock}
          disabled={isLocking || isLoadingPreview || requirement?.isMet === false}
          className={css`
            width: 100%;
          `}
        >
          {isLoadingPreview
            ? t("lock-chapter-checking")
            : isLocking
              ? t("locking-chapter")
              : t("lock-chapter")}
        </Button>
        {(error || previewError) && <ErrorNotice error={(error ?? previewError) as Error} />}
      </div>
    </div>
  )
}

export default LockChapterUnlockedView
