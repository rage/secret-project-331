"use client"

import { css, cx } from "@emotion/css"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import type { SuotarApiCallRow, SuotarEndpoint } from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"

import { ALIGN_END, CREDIT_REGISTRATION_NS } from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import { codeValueCss, noteCss, stackedCellCss } from "../styles"
import { suotarEndpointLabel } from "./adminCreditRegistrationCopy"
import { TONE_INK } from "./AdminStateLabel"
import HttpStatusBadge from "./HttpStatusBadge"

type CallOutcome = Pick<
  SuotarApiCallRow,
  "http_status" | "succeeded" | "request_level_error_code" | "duration_ms"
>

type ItemCounts = Pick<
  SuotarApiCallRow,
  "ok_item_count" | "pending_item_count" | "error_item_count"
>

const FAILED_ICON_SIZE = 14

const failedCountCss = css`
  display: inline-flex;
  gap: var(--space-2);
  align-items: center;
`

/** The endpoint in plain words over its wire name, which is what the logs and filters use. */
export const SuotarEndpointCell: React.FC<{ endpoint: SuotarEndpoint }> = ({ endpoint }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <span className={stackedCellCss}>
      <span>{suotarEndpointLabel(t, endpoint)}</span>
      <code className={cx(noteCss, codeValueCss)}>{endpoint}</code>
    </span>
  )
}

/** Whether the request itself went through, with the registry's request-level code under it. */
export const CallStatusCell: React.FC<{ call: CallOutcome }> = ({ call }) => (
  <span className={stackedCellCss}>
    <HttpStatusBadge httpStatus={call.http_status} succeeded={call.succeeded} />
    {call.request_level_error_code && (
      <code className={cx(noteCss, codeValueCss)}>{call.request_level_error_code}</code>
    )}
  </span>
)

/** How long the call took, in milliseconds. */
export const tookColumn = <T extends CallOutcome>(
  t: CreditRegistrationTFunction,
): TableColumnDef<T> => ({
  id: COLUMN_ID.duration,
  header: t("credit-registration-admin-column-duration-ms"),
  meta: { align: ALIGN_END, nowrap: true },
  cell: ({ row: { original: call } }) => call.duration_ms ?? <AbsentValue />,
})

/** The batch's OK / Waiting / Failed item counts; Failed is tinted only when there are any. */
export const itemCountColumns = <T extends ItemCounts>(
  t: CreditRegistrationTFunction,
): TableColumnDef<T>[] => [
  {
    id: COLUMN_ID.ok,
    header: t("credit-registration-admin-column-ok"),
    meta: { align: ALIGN_END, nowrap: true },
    cell: ({ row: { original: call } }) => call.ok_item_count,
  },
  {
    id: COLUMN_ID.waiting,
    header: t("credit-registration-admin-column-waiting"),
    meta: { align: ALIGN_END, nowrap: true },
    cell: ({ row: { original: call } }) => call.pending_item_count,
  },
  {
    id: COLUMN_ID.failed,
    header: t("credit-registration-admin-column-failed"),
    meta: { align: ALIGN_END, nowrap: true },
    cell: ({ row: { original: call } }) =>
      call.error_item_count > 0 ? (
        <span className={failedCountCss}>
          <ExclamationTriangle size={FAILED_ICON_SIZE} className={TONE_INK.failed} aria-hidden />
          {call.error_item_count}
        </span>
      ) : (
        call.error_item_count
      ),
  },
]
