"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import { failureText } from "@/components/lti/scores/scoreTexts"
import { resendLtiScoresMutation } from "@/generated/api/@tanstack/react-query.generated"
import type { ExamHoldReason, ExamLtiScore, LtiScoreStatus } from "@/generated/api/types.generated"
import { useTableRowVirtualizer } from "@/hooks/useTableRowVirtualizer"
import { formatUserName } from "@/hooks/useUserDetails"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import { Badge, Button, Link, Table } from "@/shared-module/components"

const DASH = "–"
const COLUMN = {
  learner: "learner",
  state: "state",
  detail: "detail",
  sentAt: "sent-at",
  resend: "resend",
} as const

const STOPPED = { key: "score-stop-stopped", tone: "neutral" } as const
const STATUSES = {
  waiting: { key: "grade-sync-state-waiting", tone: "info" },
  failing: { key: "grade-sync-state-retrying", tone: "warning" },
  sent: { key: "grade-sync-state-sent", tone: "success" },
  nothing: { key: "grade-sync-state-nothing", tone: "neutral" },
  given_up: { key: "grade-sync-state-failed", tone: "danger" },
} as const satisfies Record<LtiScoreStatus, unknown>

const HOLD_REASONS = {
  no_end_time: "grade-sync-hold-no-end-time",
  not_ended: "grade-sync-hold-not-ended",
  just_ended: "grade-sync-hold-just-ended",
  grade_hidden: "grade-sync-hold-grade-hidden",
  grade_missing: "grade-sync-hold-grade-missing",
  grading_unfinished: "grade-sync-hold-grading-unfinished",
} as const satisfies Record<ExamHoldReason, string>

const secondaryCss = css`
  display: block;
  color: var(--color-gray-600);
  overflow-wrap: anywhere;
`

const learnerName = (score: ExamLtiScore) => formatUserName(score) || score.user_id

/** Why a score has not been sent. */
const Detail: React.FC<{ score: ExamLtiScore }> = ({ score }) => {
  const { t } = useTranslation(LTI_NS)
  const failure = failureText(score, score.is_learner)
  if (failure) {
    return (
      <>
        {t(failure)}
        <span className={secondaryCss}>{score.last_error}</span>
      </>
    )
  }
  return score.hold_reason ? t(HOLD_REASONS[score.hold_reason]) : DASH
}

interface ExamScoreTableProps {
  scores: ExamLtiScore[]
  /** Whether staff have stopped the link's scores. */
  isStopped: boolean
  caption: string
  canResend: boolean
  onResent: () => unknown
}

/** The score of each learner who has opened the exam through one link. */
const ExamScoreTable: React.FC<ExamScoreTableProps> = ({
  scores,
  isStopped,
  caption,
  canResend,
  onResent,
}) => {
  const { t } = useTranslation(LTI_NS)
  const resend = useToastMutationOptions(
    resendLtiScoresMutation(),
    { notify: true, method: "POST", successMessage: t("grade-sync-queued") },
    { onSuccess: onResent },
  )

  return (
    <Table
      caption={caption}
      responsive="stack"
      useRowVirtualizer={useTableRowVirtualizer}
      rowKey={(row) => row.id}
      rows={scores}
      emptyState={t("grade-sync-no-learners")}
      columns={[
        {
          id: COLUMN.learner,
          header: t("common-learner"),
          cell: ({ row: { original: row } }) => (
            <>
              <Link href={manageUserRoute(row.user_id)} prefetch={false}>
                {learnerName(row)}
              </Link>
              <span className={secondaryCss}>{row.email}</span>
            </>
          ),
        },
        {
          id: COLUMN.state,
          header: t("common-state"),
          cell: ({ row: { original: row } }) => {
            const { key, tone } =
              isStopped && row.status !== "sent" ? STOPPED : STATUSES[row.status]
            return <Badge tone={tone}>{t(key)}</Badge>
          },
        },
        {
          id: COLUMN.detail,
          header: t("grade-sync-detail"),
          meta: { minWidth: "12rem" },
          cell: ({ row: { original: row } }) => (isStopped ? DASH : <Detail score={row} />),
        },
        {
          id: COLUMN.sentAt,
          header: t("grade-sync-sent-at"),
          meta: { minWidth: "10rem", nowrap: true },
          cell: ({ row: { original: row } }) =>
            row.sent_at ? <ZonedTimestamp at={row.sent_at} /> : DASH,
        },
        {
          id: COLUMN.resend,
          header: t("grade-sync-resend"),
          cell: ({ row: { original: row } }) =>
            canResend ? (
              <Button
                variant="tertiary"
                size="small"
                disabled={resend.isPending}
                aria-label={`${t("grade-sync-resend")}: ${learnerName(row)}`}
                onClick={() =>
                  resend.mutate({
                    path: { id: row.resource_link_id },
                    body: { user_id: row.user_id },
                  })
                }
              >
                {t("grade-sync-resend")}
              </Button>
            ) : (
              DASH
            ),
        },
      ]}
    />
  )
}

export default ExamScoreTable
