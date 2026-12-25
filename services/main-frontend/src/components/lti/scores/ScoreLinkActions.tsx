"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import {
  resendLtiScoresMutation,
  setLtiScoresStoppedMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiLineItemStatus } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { Button, ConfirmDialog } from "@/shared-module/components"

const buttonsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
`

const RESEND = {
  title: "course-score-resend-confirm-title",
  body: "course-score-resend-confirm-description",
  action: "grade-sync-resend",
} as const
const STOP = {
  title: "score-stop-stop-title",
  body: "score-stop-stop-body",
  action: "score-stop-stop",
} as const
const START = {
  title: "score-stop-start-title",
  body: "score-stop-start-body",
  action: "score-stop-start",
} as const

type Action = typeof RESEND | typeof STOP | typeof START

interface ScoreLinkActionsProps {
  link: {
    resource_link_id: string
    line_item: LtiLineItemStatus
    scores_stopped_at?: string | null
  }
  /** Tells the link apart from the others on the page. */
  name: string
  onChange: () => Promise<unknown>
}

/** Sends the scores of everyone who has opened a link again, or stops or starts them. */
const ScoreLinkActions: React.FC<ScoreLinkActionsProps> = ({ link, name, onChange }) => {
  const { t } = useTranslation(LTI_NS)
  const [asked, setAsked] = useState<Action | null>(null)
  const path = { id: link.resource_link_id }
  const isStopped = Boolean(link.scores_stopped_at)
  const resend = useToastMutationOptions(
    resendLtiScoresMutation(),
    { notify: true, method: "POST", successMessage: t("course-score-resend-queued") },
    { onSuccess: onChange },
  )
  const setStopped = useToastMutationOptions(
    setLtiScoresStoppedMutation(),
    {
      notify: true,
      method: "PUT",
      successMessage: isStopped ? t("score-stop-started-message") : t("score-stop-stopped-message"),
    },
    { onSuccess: onChange },
  )
  // Sending again also checks the grade column again.
  const canResend = !isStopped && link.line_item !== "missing"
  const actions: Action[] = [...(canResend ? [RESEND] : []), isStopped ? START : STOP]

  return (
    <>
      <div className={buttonsCss}>
        {actions.map((action) => (
          <Button
            key={action.action}
            variant="tertiary"
            size="small"
            aria-label={`${t(action.action)}: ${name}`}
            onClick={() => setAsked(action)}
          >
            {t(action.action)}
          </Button>
        ))}
      </div>
      {asked && (
        <ConfirmDialog
          open
          onClose={() => setAsked(null)}
          title={t(asked.title, { link: name })}
          description={t(asked.body)}
          confirmLabel={t(asked.action)}
          onConfirm={async () => {
            try {
              await (asked === RESEND
                ? resend.mutateAsync({ path, body: {} })
                : setStopped.mutateAsync({ path, body: { is_stopped: asked === STOP } }))
              setAsked(null)
            } catch {
              // The toast tells the error; the dialog stays for another try.
            }
          }}
        />
      )}
    </>
  )
}

export default ScoreLinkActions
