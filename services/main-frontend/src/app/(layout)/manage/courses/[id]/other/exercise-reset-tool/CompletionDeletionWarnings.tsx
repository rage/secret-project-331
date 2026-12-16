"use client"

import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import type { CompletionDeletedInReset, UserDetail } from "@/generated/api/types.generated"
import { Infobox } from "@/shared-module/components"

interface Props {
  deletedCompletions: CompletionDeletedInReset[]
  users: UserDetail[]
}

const listCss = css`
  margin: 0.5rem 0 0;
  padding-left: 1.25rem;
`

const stackCss = css`
  display: flex;
  flex-direction: column;
  gap: 1rem;
`

const CompletionDeletionWarnings: React.FC<Props> = ({ deletedCompletions, users }) => {
  const { t } = useTranslation()

  if (deletedCompletions.length === 0) {
    return <p>{t("reset-completions-none-to-delete")}</p>
  }

  const describe = (completion: CompletionDeletedInReset) => {
    const user = users.find((u) => u.user_id === completion.user_id)
    const name = `${user?.first_name ?? ""} ${user?.last_name ?? ""}`.trim()
    const moduleName = completion.course_module_name ?? t("default-module")
    return `${name || (user?.email ?? completion.user_id)} (${moduleName})`
  }
  const renderList = (completions: CompletionDeletedInReset[]) => (
    <ul className={listCss}>
      {completions.map((completion) => (
        <li key={`${completion.user_id}-${completion.course_module_id}`}>{describe(completion)}</li>
      ))}
    </ul>
  )

  const stillEligible = deletedCompletions.filter((c) => c.still_eligible_for_automatic_completion)
  const possiblyInSisu = deletedCompletions.filter((c) => c.possibly_registered_to_study_registry)

  return (
    <div className={stackCss}>
      <div>
        <p>{t("reset-completions-to-delete")}</p>
        {renderList(deletedCompletions)}
      </div>
      {stillEligible.length > 0 && (
        <Infobox
          // oxlint-disable-next-line i18next/no-literal-string
          tone="warning"
          heading={t("reset-completions-still-eligible-heading")}
        >
          <p>{t("reset-completions-still-eligible-message")}</p>
          {renderList(stillEligible)}
        </Infobox>
      )}
      {possiblyInSisu.length > 0 && (
        <Infobox
          // oxlint-disable-next-line i18next/no-literal-string
          tone="warning"
          heading={t("reset-completions-possibly-in-sisu-heading")}
        >
          <p>{t("reset-completions-possibly-in-sisu-message")}</p>
          {renderList(possiblyInSisu)}
        </Infobox>
      )}
    </div>
  )
}

export default CompletionDeletionWarnings
