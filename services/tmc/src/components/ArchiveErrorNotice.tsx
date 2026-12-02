import { css, cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { AnswerArchiveError } from "@/hooks/useIframeProtocol"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { Button } from "@/shared-module/components/components/Button"
import { Infobox } from "@/shared-module/components/components/Infobox"

import { infoboxParagraphCss, wrappingButtonCss } from "./AnswerBrowserExercise/styles"

const MESSAGE_KEYS = {
  load: "answer-load-failed",
  save: "answer-save-failed",
  "model-solution": "model-solution-load-failed",
} as const satisfies Record<AnswerArchiveError, string>

const RETRY_KEYS = {
  load: "retry-load-answer",
  save: "retry-save-answer",
  "model-solution": "retry-load-model-solution",
} as const satisfies Record<AnswerArchiveError, string>

const messageCss = css`
  margin-bottom: var(--space-3);
`

/** A failed archive read or write, with a button that retries exactly that. */
const ArchiveErrorNotice: React.FC<{
  error: AnswerArchiveError
  onRetry: () => void
  className?: string
}> = ({ error, onRetry, className }) => {
  const { t } = useTranslation()
  return (
    // oxlint-disable-next-line i18next/no-literal-string -- tone name
    <Infobox {...omitUndefined({ className })} tone="warning" announce>
      <p className={cx(infoboxParagraphCss, messageCss)}>{t(MESSAGE_KEYS[error])}</p>
      <Button className={wrappingButtonCss} variant="tertiary" size="medium" onPress={onRetry}>
        {t(RETRY_KEYS[error])}
      </Button>
    </Infobox>
  )
}

export default ArchiveErrorNotice
