"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import type { AdminAccountSearchResult } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import type { TableColumnDef } from "@/shared-module/components"
import { Table } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, SINGLE_SELECTION } from "../constants"
import { EmailAddress } from "../EmailAddress"
import { noteCss } from "../styles"
import { ZonedTimestamp } from "../ZonedTimestamp"
import { LOOK_INTO_COLUMN } from "./lookIntoColumnIds"
import PickerNoneOption from "./PickerNoneOption"

const NONE_OPTION = "look-into-no-other-account"

/** `AccountPicker`'s `value` for "No other account found". */
export const NONE_PICK = "none"

/** Only an account holding a student number can be the old account a number is freed from. */
const holdsStudentNumber = (result: AdminAccountSearchResult) => Boolean(result.student_number)

/**
 * Step 3's choice: one of the accounts the search found, with its detail under it while picked, or
 * no other account. The table and the "none" radio are one choice; picking either clears the
 * other.
 */
const AccountPicker: React.FC<{
  accounts: readonly AdminAccountSearchResult[]
  /** The picked account's user id, `"none"`, or `null` before a pick. */
  value: string | null
  onPick: (account: AdminAccountSearchResult) => void
  onPickNone: () => void
  renderDetail: (account: AdminAccountSearchResult) => React.ReactNode
  /** Names the table for assistive tech; the same words as the section heading above it. */
  caption: string
  /** What picking "No other account found" leads to. */
  noneDescription: string
}> = ({ accounts, value, onPick, onPickNone, renderDetail, caption, noneDescription }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const pickedKey = value !== null && value !== NONE_PICK ? value : null

  const columns: TableColumnDef<AdminAccountSearchResult>[] = [
    {
      id: LOOK_INTO_COLUMN.name,
      header: t("label-name"),
      cell: ({ row: { original } }) =>
        formatUserName(original.account) || (
          <span className={noteCss}>{t("credit-registration-look-into-none")}</span>
        ),
    },
    {
      id: LOOK_INTO_COLUMN.email,
      header: t("label-email"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => <EmailAddress address={original.account.email} />,
    },
    {
      id: LOOK_INTO_COLUMN.studentNumber,
      header: t("credit-registration-look-into-column-linked-number"),
      cell: ({ row: { original } }) =>
        original.student_number ?? (
          <span className={noteCss}>{t("credit-registration-look-into-none")}</span>
        ),
    },
    {
      id: LOOK_INTO_COLUMN.created,
      header: t("credit-registration-look-into-column-created"),
      cell: ({ row: { original } }) => <ZonedTimestamp at={original.account.created_at} />,
    },
  ]

  return (
    <div>
      {accounts.length > 0 && (
        <Table
          caption={caption}
          columns={columns}
          rows={[...accounts]}
          rowKey={(result) => result.account.user_id}
          selection={{
            mode: SINGLE_SELECTION,
            selectedKeys: pickedKey === null ? [] : [pickedKey],
            onChange: (keys) => {
              const key = [...keys][0]
              const account = accounts.find((each) => each.account.user_id === key)
              if (account) {
                onPick(account)
              }
            },
            isRowSelectable: holdsStudentNumber,
            rowLabel: (result) => formatUserName(result.account) || result.account.email,
          }}
          expandableRow={renderDetail}
          expandedRowKeys={pickedKey === null ? [] : [pickedKey]}
        />
      )}
      <PickerNoneOption
        name={NONE_OPTION}
        label={t("credit-registration-look-into-no-other-account")}
        description={noneDescription}
        isPicked={value === NONE_PICK}
        onPick={onPickNone}
      />
    </div>
  )
}

export default AccountPicker
