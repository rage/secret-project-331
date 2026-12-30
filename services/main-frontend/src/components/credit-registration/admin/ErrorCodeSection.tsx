"use client"

import { css, cx } from "@emotion/css"
import { ArrowDownLine, ArrowUpLine } from "@vectopus/atlas-icons-react"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type { CreditRegistrationErrorCode } from "@/generated/api/types.generated"
import {
  Badge,
  Button,
  Link,
  QueryResult,
  Table,
  codeValueCss,
  metaCss,
  subheadingCss,
} from "@/shared-module/components"

import {
  ALIGN_END,
  BADGE_COMPACT,
  BUTTON_TERTIARY,
  CREDIT_REGISTRATION_NS,
  LINK_QUIET,
  QUIET_REFRESH,
  TABLE_STACK,
  TONE,
} from "../constants"
import { failureOwner, failureOwnerLabel } from "../registrationFailures"
import { controlCss, controlsCss, stackedCellCss, subsectionCss } from "../styles"
import {
  adminErrorShortLabel,
  retryabilityLabel,
  retryabilityTone,
} from "./adminCreditRegistrationCopy"
import { useCreditRegistrationErrorsByCode } from "./adminCreditRegistrationHooks"
import { registrationsListHref } from "./registrationsListUrl"
import { DAY_SECS, useWindowSecsParam, WindowSecsSelect } from "./WindowSecsSelect"

const signed = (delta: number): string => (delta > 0 ? `+${delta}` : String(delta))

const deltaCss = css`
  display: inline-flex;
  gap: var(--space-1);
  align-items: center;
  font-variant-numeric: tabular-nums;
`

const risingIconCss = css`
  color: var(--color-crimson-700);
`

const fallingIconCss = css`
  color: var(--color-green-700);
`

const DELTA_ICON_SIZE = 12

/**
 * Which error codes the window's failures ended on, against the previous window. The counts are
 * failure events; "Registrations now" is the live rows carrying the code, which is what its link
 * and `onSelectRows` act on.
 */
const ErrorCodeSection: React.FC<{
  onSelectRows: (errorCode: CreditRegistrationErrorCode) => void
}> = ({ onSelectRows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const { control, windowSecs } = useWindowSecsParam(DAY_SECS)
  const errorsQuery = useCreditRegistrationErrorsByCode(windowSecs)
  const codes = errorsQuery.data?.codes ?? []
  const failureCount = codes.reduce((sum, row) => sum + row.current_count, 0)

  return (
    <div className={subsectionCss}>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-error-codes")}
      </h3>
      <div className={controlsCss}>
        <div className={controlCss}>
          <WindowSecsSelect control={control} includeMonth />
        </div>
      </div>
      {errorsQuery.data && (
        <p className={metaCss}>
          {t("credit-registration-admin-error-code-summary", {
            codes: codes.length,
            failures: failureCount,
          })}
        </p>
      )}
      <QueryResult query={errorsQuery} refreshIndicator={QUIET_REFRESH}>
        {(errors) => {
          // Every row is "new" when there was no previous window to compare against, and a
          // marker on every row marks nothing.
          const hadPreviousWindow = errors.codes.some((row) => row.previous_count > 0)
          return (
            <Table
              labelledBy={headingId}
              rowKey={(row) => row.error_code}
              rows={errors.codes}
              emptyState={t("credit-registration-admin-no-errors-in-window")}
              responsive={TABLE_STACK}
              columns={[
                {
                  id: COLUMN_ID.whatFailed,
                  header: t("credit-registration-admin-column-what-failed"),
                  meta: { grow: 2, minWidth: "14rem" },
                  cell: ({ row: { original: row } }) => (
                    <span className={stackedCellCss}>
                      <span>{adminErrorShortLabel(t, row.error_code)}</span>
                      <code className={cx(metaCss, codeValueCss)}>{row.error_code}</code>
                    </span>
                  ),
                },
                {
                  id: COLUMN_ID.whoFixesThis,
                  header: t("credit-registration-admin-column-who-fixes-this"),
                  meta: { minWidth: "9rem" },
                  cell: ({ row: { original: row } }) =>
                    failureOwnerLabel(t, failureOwner(row.error_code)),
                },
                {
                  id: COLUMN_ID.retryability,
                  header: t("credit-registration-admin-column-retryability"),
                  meta: { minWidth: "9rem" },
                  // A pill on every row is chrome; only the codes an admin must fix earn one.
                  cell: ({ row: { original: row } }) => {
                    const label = retryabilityLabel(t, row.retryability)
                    return retryabilityTone(row.retryability) === TONE.DANGER ? (
                      <Badge tone={TONE.DANGER} size={BADGE_COMPACT}>
                        {label}
                      </Badge>
                    ) : (
                      label
                    )
                  },
                },
                {
                  id: COLUMN_ID.inWindow,
                  header: t("credit-registration-admin-column-in-window"),
                  meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
                  cell: ({ row: { original: row } }) => row.current_count,
                },
                {
                  id: COLUMN_ID.change,
                  header: t("credit-registration-admin-column-change"),
                  meta: { align: ALIGN_END, minWidth: "6rem", nowrap: true },
                  cell: ({ row: { original: row } }) => {
                    const delta = row.current_count - row.previous_count
                    if (hadPreviousWindow && row.previous_count === 0) {
                      return t("credit-registration-admin-new-this-window")
                    }
                    return (
                      <span className={cx(deltaCss, delta === 0 && metaCss)}>
                        {delta > 0 && (
                          <ArrowUpLine
                            size={DELTA_ICON_SIZE}
                            className={risingIconCss}
                            aria-hidden
                          />
                        )}
                        {delta < 0 && (
                          <ArrowDownLine
                            size={DELTA_ICON_SIZE}
                            className={fallingIconCss}
                            aria-hidden
                          />
                        )}
                        {signed(delta)}
                      </span>
                    )
                  },
                },
                {
                  id: COLUMN_ID.students,
                  header: t("credit-registration-admin-column-students"),
                  meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
                  cell: ({ row: { original: row } }) => row.user_count,
                },
                {
                  id: COLUMN_ID.courses,
                  header: t("credit-registration-admin-column-courses"),
                  meta: { align: ALIGN_END, minWidth: "5rem", nowrap: true },
                  cell: ({ row: { original: row } }) => row.course_count,
                },
                {
                  id: COLUMN_ID.lastSeen,
                  header: t("credit-registration-admin-column-last-seen"),
                  meta: { minWidth: "8rem", nowrap: true },
                  cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.last_seen_at} />,
                },
                {
                  id: COLUMN_ID.registrationsNow,
                  header: t("credit-registration-admin-column-registrations-now"),
                  meta: { align: ALIGN_END, minWidth: "9rem" },
                  cell: ({ row: { original: row } }) =>
                    row.live_count === 0 ? (
                      0
                    ) : (
                      <span className={stackedCellCss}>
                        <Link
                          href={registrationsListHref({
                            errorCodes: [row.error_code],
                            includeNotStarted: true,
                          })}
                          appearance={LINK_QUIET}
                        >
                          {row.live_count}
                        </Link>
                        <Button
                          variant={BUTTON_TERTIARY}
                          size="small"
                          onClick={() => onSelectRows(row.error_code)}
                        >
                          {t("credit-registration-admin-select-these-rows")}
                        </Button>
                      </span>
                    ),
                },
              ]}
            />
          )
        }}
      </QueryResult>
    </div>
  )
}

export default ErrorCodeSection
