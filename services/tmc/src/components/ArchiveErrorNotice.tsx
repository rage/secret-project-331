import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { Infobox } from "@/shared-module/components/components/Infobox"

/** A failed archive read or write, with a retry button. */
const ArchiveErrorNotice: React.FC<{ message: string; onRetry: () => void }> = ({
  message,
  onRetry,
}) => {
  const { t } = useTranslation()
  return (
    <Infobox
      className={css`
        margin-bottom: var(--space-4);
      `}
      // oxlint-disable-next-line i18next/no-literal-string -- tone name
      tone="warning"
      announce
    >
      <p
        className={css`
          margin: 0 0 var(--space-3);
        `}
      >
        {message}
      </p>
      <Button variant="secondary" size="small" onPress={onRetry}>
        {t("try-again")}
      </Button>
    </Infobox>
  )
}

export default ArchiveErrorNotice
