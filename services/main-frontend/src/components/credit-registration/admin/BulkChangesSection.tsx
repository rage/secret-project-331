"use client"

import React, { useEffect, useId, useMemo, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import AbsentValue from "@/components/credit-registration/AbsentValue"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type { AdminCreditRegistrationRow } from "@/generated/api/types.generated"
import { zSisuCatalogCheck } from "@/generated/api/zod.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import { Button, Checkbox, QueryResult, Select, Table, TextField } from "@/shared-module/components"

import { BUTTON_TERTIARY, CREDIT_REGISTRATION_NS, QUIET_REFRESH, TABLE_STACK } from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import { verdictStatusLine } from "../enrolmentVerdictCopy"
import { sisuCauseText, sisuCheckName } from "../sisu/sisuCopy"
import {
  breakAnywhereCss,
  codeValueCss,
  controlCss,
  controlsCss,
  noteCss,
  rowCss,
  stackedCellCss,
  subheadingCss,
  subsectionCss,
  toolbarCheckboxCss,
  toolbarCss,
} from "../styles"
import AdminBulkTransitionDialog from "./AdminBulkTransitionDialog"
import { adminLedgerStateLabel, ERROR_CODES } from "./adminCreditRegistrationCopy"
import {
  useAdminCreditRegistrations,
  useCreditRegistrationCourseStats,
  useInvalidateAttentionItems,
} from "./adminCreditRegistrationHooks"
import AdminRequeueRetryableDialog from "./AdminRequeueRetryableDialog"
import AdminStateLabel from "./AdminStateLabel"
import type { BulkPickerFilter } from "./bulkPicker"
import {
  BULK_PARAM,
  bulkListQuery,
  bulkPickerFilterFrom,
  fetchAllMatchingRows,
  isNarrowed,
  PICKABLE_VERDICTS,
  verdictFilterLabel,
} from "./bulkPicker"
import { BULK_BATCH_SIZE } from "./bulkRun"
import { courseFacetOptions } from "./courseFacet"
import { ALL_STATES } from "./queueBuckets"
import { registrationStatusLines } from "./registrationStatus"
import StudentCell, { STUDENT_COLUMN_MIN_WIDTH } from "./StudentCell"
import { TIMELINE_PHASES, timelinePhaseLabel } from "./timelineSteps"
import type { FilterFieldDescriptor } from "./useFilteredAdminQuery"
import { selectFilterField, useFilteredAdminQuery } from "./useFilteredAdminQuery"

/** The rows listed for picking one by one: one bulk call's worth. */
const LISTED_ROWS = BULK_BATCH_SIZE

const ANY = ""
const TRUE = "true"
const FALSE = "false"

interface PickerFields {
  state: string
  errorCode: string
  courseId: string
  phase: string
  needsAttention: boolean
  sisuCheck: string
  sisuCourseCode: string
  verdict: string
  reacted: string
}

const FILTER_FIELDS: FilterFieldDescriptor<PickerFields>[] = [
  selectFilterField(BULK_PARAM.state, "state"),
  selectFilterField(BULK_PARAM.errorCode, "errorCode"),
  selectFilterField(BULK_PARAM.courseId, "courseId"),
  selectFilterField(BULK_PARAM.phase, "phase"),
  selectFilterField(BULK_PARAM.sisuCheck, "sisuCheck"),
  selectFilterField(BULK_PARAM.verdict, "verdict"),
  selectFilterField(BULK_PARAM.reacted, "reacted"),
  {
    param: BULK_PARAM.needsAttention,
    field: "needsAttention",
    fromParam: (raw) => raw === TRUE,
    toParam: (value) => (value ? TRUE : undefined),
  },
]

/** The Sisu problem a row is held up by, in words; `null` when none is known. */
const sisuProblemText = (
  t: CreditRegistrationTFunction,
  row: AdminCreditRegistrationRow,
): string | null => {
  const setupProblem = row.blocking_problem?.sisu_setup_problem
  if (setupProblem && row.blocking_problem) {
    return t("credit-registration-admin-sisu-problem-on-code", {
      problem: sisuCheckName(t, setupProblem.check_id),
      code: row.blocking_problem.subject,
    })
  }
  const cause = row.sisu_cause
  if (!cause || cause.cause === "unknown") {
    return null
  }
  if (cause.cause === "known_problem") {
    return cause.check_ids.map((checkId) => sisuCheckName(t, checkId)).join(", ")
  }
  return sisuCauseText(t, cause)
}

/** The Needs attention section the filter is exactly, in words, for the prefilled reason. */
const reasonSectionOf = (
  t: CreditRegistrationTFunction,
  filter: BulkPickerFilter,
  count: number,
): string | null => {
  if (!filter.needsAttention) {
    return null
  }
  if (filter.sisuCheck && filter.sisuCourseCode) {
    return t("credit-registration-admin-bulk-section-sisu-problem", {
      count,
      problem: sisuCheckName(t, filter.sisuCheck),
      code: filter.sisuCourseCode,
    })
  }
  if (filter.phase) {
    return t("credit-registration-admin-bulk-section-phase", {
      count,
      phase: timelinePhaseLabel(t, filter.phase),
    })
  }
  return null
}

/**
 * Moves many registrations at once: "Send everything again", and a row picker feeding the bulk
 * dialog. Its filters live in the URL, which is how "Select these rows" elsewhere lands here
 * already narrowed.
 */
const BulkChangesSection: React.FC = () => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const courseStatsQuery = useCreditRegistrationCourseStats()
  const invalidateAttentionItems = useInvalidateAttentionItems()
  const {
    control,
    handleSubmit,
    applyParams,
    query: filter,
  } = useFilteredAdminQuery<PickerFields, BulkPickerFilter>(
    FILTER_FIELDS,
    (filters) => bulkPickerFilterFrom(filters.param),
    {
      manualDefaults: (filters) => ({
        sisuCourseCode: filters.param(BULK_PARAM.sisuCourseCode) ?? "",
      }),
    },
  )
  const filterKey = JSON.stringify(filter)
  const hasFilter = isNarrowed(filter)

  const [selectedKeys, setSelectedKeys] = useState<ReadonlySet<string>>(() => new Set())
  // Every matching row, once fetched for a selection larger than the list shows.
  const [allMatchingRows, setAllMatchingRows] = useState<AdminCreditRegistrationRow[] | null>(null)
  const [fetchProgress, setFetchProgress] = useState<{ fetched: number; total: number } | null>(
    null,
  )
  const [fetchError, setFetchError] = useState<unknown>(null)
  const [dialogRows, setDialogRows] = useState<readonly AdminCreditRegistrationRow[] | null>(null)
  const clearSelection = () => {
    setSelectedKeys(new Set())
    setAllMatchingRows(null)
  }
  // A "Select all matching" fetch still running when the filter changes must not land its rows.
  const latestFilterKey = useRef(filterKey)
  useEffect(() => {
    latestFilterKey.current = filterKey
    setSelectedKeys(new Set())
    setAllMatchingRows(null)
    setFetchError(null)
    setFetchProgress(null)
  }, [filterKey])

  const rowsQuery = useAdminCreditRegistrations(bulkListQuery(filter, LISTED_ROWS), {
    // A list that reshuffles while rows are being picked would change what the dialog acts on.
    paused: selectedKeys.size > 0 || allMatchingRows !== null || dialogRows !== null,
    enabled: hasFilter,
  })
  const rows = useMemo(
    () => (hasFilter ? (rowsQuery.data?.data ?? []) : []),
    [hasFilter, rowsQuery.data],
  )
  const selectedRows = allMatchingRows ?? rows.filter((row) => selectedKeys.has(row.id))

  // True while the filter is still the one this render saw.
  const isStillCurrent = () => latestFilterKey.current === filterKey
  const selectAllMatching = async () => {
    setFetchError(null)
    setFetchProgress({ fetched: 0, total: rowsQuery.data?.total_count ?? 0 })
    try {
      const all = await fetchAllMatchingRows(filter, (fetched, total) => {
        if (isStillCurrent()) {
          setFetchProgress({ fetched, total })
        }
      })
      if (isStillCurrent()) {
        setAllMatchingRows(all)
        setSelectedKeys(new Set(rows.map((row) => row.id)))
      }
    } catch (error) {
      if (isStillCurrent()) {
        setFetchError(error)
      }
    } finally {
      if (isStillCurrent()) {
        setFetchProgress(null)
      }
    }
  }

  const courseOptions = useMemo(
    () => courseFacetOptions(courseStatsQuery.data?.credit_units ?? []),
    [courseStatsQuery.data?.credit_units],
  )
  const sisuCheckOptions = useMemo(
    () =>
      zSisuCatalogCheck.options
        .map((checkId) => ({ value: checkId, label: sisuCheckName(t, checkId) }))
        .toSorted((a, b) => a.label.localeCompare(b.label, i18n.language)),
    [t, i18n.language],
  )
  const format = (value: number) => value.toLocaleString(i18n.language)

  return (
    <div className={subsectionCss}>
      <div className={rowCss}>
        <AdminRequeueRetryableDialog />
      </div>
      <h3 id={headingId} className={subheadingCss}>
        {t("credit-registration-heading-pick-rows")}
      </h3>
      <div className={controlsCss}>
        <div className={controlCss}>
          <Select
            name="phase"
            control={control}
            label={t("credit-registration-admin-column-phase")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-phase") },
              ...TIMELINE_PHASES.map((phase) => ({
                value: phase,
                label: timelinePhaseLabel(t, phase),
              })),
            ]}
          />
        </div>
        <div className={controlCss}>
          <Select
            name="state"
            control={control}
            label={t("label-state")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-state") },
              ...ALL_STATES.map((one) => ({ value: one, label: adminLedgerStateLabel(t, one) })),
            ]}
          />
        </div>
        <div className={controlCss}>
          <Select
            name="errorCode"
            control={control}
            label={t("label-error-code")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-error-code") },
              ...ERROR_CODES.map((code) => ({ value: code, label: code })),
            ]}
            searchEnabled
          />
        </div>
        <div className={controlCss}>
          <Select
            name="courseId"
            control={control}
            label={t("label-course")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-course") },
              ...courseOptions,
            ]}
            searchEnabled
          />
        </div>
        <div className={controlCss}>
          <Select
            name="sisuCheck"
            control={control}
            label={t("credit-registration-admin-filter-sisu-problem")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-sisu-problem") },
              ...sisuCheckOptions,
            ]}
            searchEnabled
          />
        </div>
        <form
          className={controlCss}
          onSubmit={handleSubmit((fields) =>
            applyParams({ [BULK_PARAM.sisuCourseCode]: fields.sisuCourseCode.trim() }),
          )}
        >
          <TextField
            name="sisuCourseCode"
            control={control}
            label={t("credit-registration-admin-filter-sisu-course-code")}
            description={t("credit-registration-admin-filter-sisu-course-code-description")}
          />
        </form>
        <div className={controlCss}>
          <Select
            name="verdict"
            control={control}
            label={t("credit-registration-admin-filter-verdict")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-verdict") },
              ...PICKABLE_VERDICTS.map((verdict) => ({
                value: verdict,
                label: verdictFilterLabel(t, verdict),
              })),
            ]}
          />
        </div>
        <div className={controlCss}>
          <Select
            name="reacted"
            control={control}
            label={t("credit-registration-admin-filter-reaction")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-reaction") },
              { value: FALSE, label: t("credit-registration-admin-filter-not-reacted-to") },
              { value: TRUE, label: t("credit-registration-admin-filter-reacted-to") },
            ]}
          />
        </div>
        <div className={toolbarCheckboxCss}>
          <Checkbox
            name="needsAttention"
            control={control}
            label={t("credit-registration-admin-filter-only-needs-attention")}
          />
        </div>
      </div>
      {!hasFilter ? (
        <p className={noteCss}>{t("credit-registration-admin-pick-rows-note")}</p>
      ) : (
        <QueryResult query={rowsQuery} refreshIndicator={QUIET_REFRESH}>
          {(page) => (
            <>
              {page.total_count > rows.length && allMatchingRows === null && (
                <div className={rowCss}>
                  <p className={noteCss}>
                    {t("credit-registration-admin-pick-rows-capped", {
                      shown: format(rows.length),
                      total: format(page.total_count),
                    })}
                  </p>
                  <Button
                    variant={BUTTON_TERTIARY}
                    size="medium"
                    isLoading={fetchProgress !== null}
                    onClick={() => void selectAllMatching()}
                  >
                    {t("credit-registration-admin-select-all-matching", {
                      count: page.total_count,
                      formattedCount: format(page.total_count),
                    })}
                  </Button>
                </div>
              )}
              {fetchProgress !== null && (
                <p className={noteCss} role="status">
                  {t("credit-registration-admin-loading-matching", {
                    fetched: format(fetchProgress.fetched),
                    total: format(fetchProgress.total),
                  })}
                </p>
              )}
              {fetchError !== null && (
                <p className={noteCss} role="alert">
                  {t("credit-registration-admin-loading-matching-failed")}
                </p>
              )}
              {selectedRows.length > 0 && (
                <div className={toolbarCss}>
                  <div className={rowCss}>
                    <span>
                      {allMatchingRows !== null
                        ? t("credit-registration-admin-all-matching-selected", {
                            count: allMatchingRows.length,
                            formattedCount: format(allMatchingRows.length),
                          })
                        : t("credit-registration-admin-selected-count", {
                            count: selectedRows.length,
                          })}
                    </span>
                    <Button
                      variant="secondary"
                      size="medium"
                      onClick={() => setDialogRows(selectedRows)}
                    >
                      {t("button-text-credit-registration-bulk-transition")}
                    </Button>
                    <Button variant={BUTTON_TERTIARY} size="medium" onClick={clearSelection}>
                      {t("credit-registration-admin-clear-selection")}
                    </Button>
                  </div>
                </div>
              )}
              <Table
                labelledBy={headingId}
                responsive={TABLE_STACK}
                rowKey={(row) => row.id}
                rows={rows}
                emptyState={t("credit-registration-admin-no-matching-rows")}
                selection={{
                  selectedKeys,
                  onChange: (keys) => {
                    setAllMatchingRows(null)
                    setSelectedKeys(keys)
                  },
                  selectAllLabel: t("credit-registration-admin-select-every-row"),
                  rowLabel: (row) =>
                    t("credit-registration-admin-select-registration", {
                      student: formatUserName(row),
                    }),
                }}
                columns={[
                  {
                    id: COLUMN_ID.student,
                    header: t("label-student"),
                    meta: { grow: 1, minWidth: STUDENT_COLUMN_MIN_WIDTH },
                    cell: ({ row: { original: row } }) => (
                      <StudentCell row={row} href={creditRegistrationItemRoute(row.id)} />
                    ),
                  },
                  {
                    id: COLUMN_ID.course,
                    header: t("label-course"),
                    meta: { grow: 1, minWidth: "11rem" },
                    cell: ({ row: { original: row } }) => (
                      <span className={stackedCellCss}>
                        <span className={breakAnywhereCss}>{row.course_name}</span>
                        <span className={noteCss}>{row.course_module_name}</span>
                      </span>
                    ),
                  },
                  {
                    id: COLUMN_ID.status,
                    header: t("label-status"),
                    meta: { grow: 2, minWidth: "16rem" },
                    cell: ({ row: { original: row } }) => {
                      const status = registrationStatusLines(t, row)
                      const verdict = row.enrolment_verdict
                      return (
                        <span className={stackedCellCss}>
                          <span>{status.next}</span>
                          <span className={noteCss}>{status.waitsOn}</span>
                          {verdict && (
                            <span className={noteCss}>
                              {verdictStatusLine(
                                t,
                                verdict.kind,
                                verdict.created_at,
                                i18n.language,
                              )}
                            </span>
                          )}
                        </span>
                      )
                    },
                  },
                  {
                    id: COLUMN_ID.state,
                    header: t("label-state"),
                    meta: { minWidth: "12rem" },
                    cell: ({ row: { original: row } }) => (
                      <span className={stackedCellCss}>
                        <AdminStateLabel state={row.state} />
                        {row.error_code && <code className={codeValueCss}>{row.error_code}</code>}
                      </span>
                    ),
                  },
                  {
                    id: COLUMN_ID.sisuSetup,
                    header: t("credit-registration-admin-filter-sisu-problem"),
                    meta: { minWidth: "12rem" },
                    cell: ({ row: { original: row } }) =>
                      sisuProblemText(t, row) ?? <AbsentValue />,
                  },
                  {
                    id: COLUMN_ID.creditRegistrationTimeInState,
                    header: t("label-credit-registration-time-in-state"),
                    meta: { minWidth: "7rem", nowrap: true },
                    cell: ({ row: { original: row } }) => (
                      <ZonedTimestamp at={row.state_changed_at} />
                    ),
                  },
                ]}
              />
            </>
          )}
        </QueryResult>
      )}
      {dialogRows !== null && (
        <AdminBulkTransitionDialog
          open
          onClose={() => setDialogRows(null)}
          rows={dialogRows}
          reasonSection={reasonSectionOf(t, filter, dialogRows.length)}
          onRunEnded={() => {
            clearSelection()
            void invalidateAttentionItems()
          }}
        />
      )}
    </div>
  )
}

export default BulkChangesSection
