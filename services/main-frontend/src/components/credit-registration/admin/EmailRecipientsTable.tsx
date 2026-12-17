"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import type { AdminLookIntoEmail } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import { Table } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS } from "../constants"
import { EmailAddress } from "../EmailAddress"
import { StackedCell } from "../StackedCell"
import { noteCss, subsectionCss } from "../styles"
import { LOOK_INTO_COLUMN } from "./lookIntoColumnIds"
import { emailKindLabel, recipientRoleLabel, revealsLines } from "./lookIntoCopy"

/**
 * One row per email an action sends: which email, the full address it goes to, and what it tells
 * the reader. Addresses are never masked here; only the emails themselves mask.
 */
const EmailRecipientsTable: React.FC<{
  emails: readonly AdminLookIntoEmail[]
  /** A line under the table, e.g. what the student does with the email. */
  note?: React.ReactNode
  /** A line under an email's name, e.g. which wording it uses. */
  kindNote?: (email: AdminLookIntoEmail) => string | null
}> = ({ emails, note, kindNote }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const columns: TableColumnDef<AdminLookIntoEmail>[] = [
    {
      id: LOOK_INTO_COLUMN.email,
      header: t("credit-registration-look-into-column-email"),
      cell: ({ row: { original } }) => (
        <StackedCell line={emailKindLabel(t, original.kind)} note={kindNote?.(original)} />
      ),
    },
    {
      id: LOOK_INTO_COLUMN.to,
      header: t("credit-registration-look-into-column-to"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => (
        <StackedCell
          line={<EmailAddress address={original.to} />}
          note={original.recipient_role && recipientRoleLabel(t, original.recipient_role)}
        />
      ),
    },
    {
      id: LOOK_INTO_COLUMN.reveals,
      header: t("credit-registration-look-into-column-reveals"),
      meta: { grow: true },
      cell: ({ row: { original } }) =>
        revealsLines(t, original.reveals).map((line) => <div key={line}>{line}</div>),
    },
  ]
  return (
    <div className={subsectionCss}>
      <Table
        caption={t("credit-registration-look-into-emails-caption")}
        columns={columns}
        rows={[...emails]}
        rowKey={(email) => `${email.kind}:${email.to}`}
        rowHover={false}
        emptyState={t("credit-registration-look-into-no-emails")}
      />
      {note && <p className={noteCss}>{note}</p>}
    </div>
  )
}

export default EmailRecipientsTable
