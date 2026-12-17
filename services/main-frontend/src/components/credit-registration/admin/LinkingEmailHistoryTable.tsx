"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { LinkingEmailOutcome, LinkingEmailToAddress } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { ErrorNotice, Spinner, Table } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, DENSITY_COMPACT } from "../constants"
import { EmailAddress, sentenceWithEmailAddress } from "../EmailAddress"
import { breakAnywhereCss, noteCss, subsectionCss } from "../styles"
import { sentenceWithTimestamp } from "../ZonedTimestamp"
import LinkingEmailSendStatus from "./LinkingEmailSendStatus"
import { LOOK_INTO_COLUMN } from "./lookIntoColumnIds"
import type { LinkingEmailHistoryKey } from "./lookIntoHooks"
import { useLinkingEmailHistory } from "./lookIntoHooks"

const SENT = "sent"
const LINK_USED_AT = "credit-registration-admin-link-used-at"
const LINK_USABLE_UNTIL = "credit-registration-admin-link-usable-until"
const CREATED_AT = "credit-registration-look-into-linking-history-created-at"
const INTRO = "credit-registration-look-into-linking-history-intro"

const introCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-2);
`

const OutcomeCell: React.FC<{ email: LinkingEmailToAddress }> = ({ email }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const outcome: LinkingEmailOutcome = email.outcome
  switch (outcome) {
    case "link_used":
      return email.link_used_at ? (
        <span>{sentenceWithTimestamp(t, LINK_USED_AT, email.link_used_at)}</span>
      ) : (
        <span>{t("credit-registration-look-into-linking-history-link-used")}</span>
      )
    case "replaced":
      return <span>{t("credit-registration-look-into-linking-history-replaced")}</span>
    case "expired":
      return <span>{t("credit-registration-admin-link-expired")}</span>
    case "usable":
      return email.link_expires_at ? (
        <span>{sentenceWithTimestamp(t, LINK_USABLE_UNTIL, email.link_expires_at)}</span>
      ) : (
        <span>{t("credit-registration-admin-link-none")}</span>
      )
  }
}

/** The send status, led by when the mail was created until it has been sent. */
const SentCell: React.FC<{ email: LinkingEmailToAddress }> = ({ email }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (email.send_status?.email_send_status === SENT) {
    return <LinkingEmailSendStatus report={email.send_status} />
  }
  return (
    <div>
      <span>{sentenceWithTimestamp(t, CREATED_AT, email.claimed_at)}</span>
      <LinkingEmailSendStatus report={email.send_status} />
    </div>
  )
}

/**
 * Every linking email we have sent to an address or about a student number, so an admin about to
 * send another sees what has already gone out. Admin-only: it shows addresses in full.
 */
const LinkingEmailHistoryTable: React.FC<{ of: LinkingEmailHistoryKey }> = ({ of }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const query = useLinkingEmailHistory(of)
  const columns: TableColumnDef<LinkingEmailToAddress>[] = [
    {
      id: LOOK_INTO_COLUMN.sent,
      header: t("credit-registration-admin-column-sent"),
      meta: { minWidth: "10rem" },
      cell: ({ row: { original } }) => <SentCell email={original} />,
    },
    {
      id: LOOK_INTO_COLUMN.to,
      header: t("credit-registration-look-into-column-to"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => <EmailAddress address={original.emailed_to} />,
    },
    {
      id: LOOK_INTO_COLUMN.course,
      header: t("label-course"),
      meta: { grow: true },
      cell: ({ row: { original } }) => (
        <span className={breakAnywhereCss}>{original.course_name}</span>
      ),
    },
    {
      id: LOOK_INTO_COLUMN.outcome,
      header: t("credit-registration-look-into-linking-history-column-outcome"),
      meta: { minWidth: "10rem" },
      cell: ({ row: { original } }) => <OutcomeCell email={original} />,
    },
  ]
  return (
    <div className={subsectionCss}>
      <div className={introCss}>
        <p className={noteCss}>
          <span>
            {"address" in of ? (
              sentenceWithEmailAddress(t, INTRO, of.address)
            ) : (
              <span>{t("credit-registration-look-into-linking-history-intro-student-number")}</span>
            )}
          </span>
        </p>
        {query.isFetching && <Spinner size="sm" />}
      </div>
      {query.isError ? (
        <ErrorNotice error={query.error} density={DENSITY_COMPACT} />
      ) : (
        <Table
          caption={t("credit-registration-look-into-linking-history-caption")}
          columns={columns}
          rows={query.data ?? []}
          rowKey={(email) => email.id}
          rowHover={false}
          emptyState={
            query.isPending ? null : t("credit-registration-look-into-linking-history-empty")
          }
        />
      )}
    </div>
  )
}

export default LinkingEmailHistoryTable
