"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type { SuotarApiCallRow, SuotarEndpoint } from "@/generated/api/types.generated"
import { includeIf } from "@/shared-module/common/utils/nullability"
import {
  Dialog,
  Pagination,
  QueryResult,
  SectionCard,
  Select,
  Table,
  TextField,
  codeValueCss,
  metaCss,
} from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, QUIET_REFRESH, TABLE_STACK } from "../constants"
import { controlCss, controlsCss, stackedCellCss } from "../styles"
import { suotarEndpointLabel } from "./adminCreditRegistrationCopy"
import { useSuotarApiCalls } from "./adminCreditRegistrationHooks"
import SuotarApiCallDetail, { SuotarApiCallBodies } from "./SuotarApiCallDetail"
import {
  CallStatusCell,
  itemCountColumns,
  SuotarEndpointCell,
  tookColumn,
} from "./suotarCallColumns"
import type { FilterFieldDescriptor } from "./useFilteredAdminQuery"
import { selectFilterField, useFilteredAdminQuery } from "./useFilteredAdminQuery"

const ROWS_PER_PAGE = 50

const PARAM_ENDPOINT = "endpoint"
const PARAM_SUCCEEDED = "succeeded"
const PARAM_WORKER = "worker_name"
const PARAM_REGISTRATION = "credit_registration_id"
/** Opens one call's bodies; `creditRegistrationSuotarApiCallRoute` links here with it. */
const PARAM_CALL = "suotar_api_call_id"
const ANY = ""
const SUCCEEDED = "true"
const FAILED = "false"
/** Sentinel for "every outcome", distinct from the unset param so that state is reachable: an
 *  unset `succeeded` param defaults the view to failures only (see `resolveSucceededFilter`). */
const ALL_OUTCOMES = "all"

// `satisfies` keeps this exhaustive over the endpoint enum, so a new one can't silently vanish
// from the filter.
const SUOTAR_ENDPOINT_KEYS = {
  resolve_persons: true,
  resolve_enrolments: true,
  import_attainments: true,
  verify_attainments: true,
  list_by_course: true,
  validate_course_codes: true,
} satisfies Record<SuotarEndpoint, true>

const ENDPOINTS = Object.keys(SUOTAR_ENDPOINT_KEYS) as SuotarEndpoint[]

const isSuotarEndpoint = (value: string | undefined): value is SuotarEndpoint =>
  value !== undefined && (ENDPOINTS as string[]).includes(value)

interface FilterFields {
  endpoint: string
  succeeded: string
  worker_name: string
  credit_registration_id: string
}

const FILTER_FIELDS: FilterFieldDescriptor<FilterFields>[] = [
  selectFilterField(PARAM_ENDPOINT, "endpoint"),
  {
    param: PARAM_SUCCEEDED,
    field: "succeeded",
    // Unset means "not chosen yet", which the query below reads as failures only; "all" is the
    // explicit opt-in to see everything, so it needs its own value distinct from unset.
    fromParam: (raw) => raw ?? FAILED,
    toParam: (value) => (value === FAILED ? undefined : (value as string)),
  },
  selectFilterField(PARAM_WORKER, "worker_name"),
]

/** `succeeded` param -> query value. Unset defaults the log to failures, `all` means no filter. */
const resolveSucceededFilter = (raw: string | undefined): boolean | undefined => {
  if (raw === undefined) {
    return false
  }
  return raw === ALL_OUTCOMES ? undefined : raw === SUCCEEDED
}

/** `worker_name` values are `"<process>/<task>"`; the task is what a reader scans for. */
const splitWorkerName = (workerName: string): { task: string; process: string | null } => {
  const slashIndex = workerName.indexOf("/")
  return slashIndex === -1
    ? { task: workerName, process: null }
    : { task: workerName.slice(slashIndex + 1), process: workerName.slice(0, slashIndex) }
}

/** The transport boundary's own log: one row per HTTP call, with the ledger rows it carried. */
const ApiLogSection: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)

  const { control, param, applyParams, handleSubmit, paginationInfo, query } =
    useFilteredAdminQuery(
      FILTER_FIELDS,
      (filters, pagination) => {
        const endpoint = filters.param(PARAM_ENDPOINT)
        const succeeded = resolveSucceededFilter(filters.param(PARAM_SUCCEEDED))
        const worker = filters.param(PARAM_WORKER)
        const registrationId = filters.param(PARAM_REGISTRATION)
        const validEndpoint = isSuotarEndpoint(endpoint) ? endpoint : undefined
        return {
          page: pagination.page,
          limit: pagination.limit,
          ...includeIf(validEndpoint, { endpoint: validEndpoint }),
          ...includeIf(succeeded !== undefined, { succeeded }),
          ...includeIf(worker, { worker_name: worker }),
          ...includeIf(registrationId, { credit_registration_id: registrationId }),
        }
      },
      {
        rowsPerPage: ROWS_PER_PAGE,
        manualDefaults: (filters) => ({
          credit_registration_id: filters.param(PARAM_REGISTRATION) ?? "",
        }),
      },
    )

  const callsQuery = useSuotarApiCalls(query)
  const linkedCallId = param(PARAM_CALL)

  return (
    <SectionCard title={t("credit-registration-heading-api-calls")}>
      <form
        className={controlsCss}
        onSubmit={handleSubmit((fields) =>
          applyParams({ [PARAM_REGISTRATION]: fields.credit_registration_id.trim() }),
        )}
      >
        <div className={controlCss}>
          <Select
            name="endpoint"
            control={control}
            label={t("label-endpoint")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-endpoint") },
              ...ENDPOINTS.map((endpoint) => ({
                value: endpoint,
                label: suotarEndpointLabel(t, endpoint),
              })),
            ]}
          />
        </div>
        <div className={controlCss}>
          <Select
            name="succeeded"
            control={control}
            label={t("label-status")}
            options={[
              { value: ALL_OUTCOMES, label: t("credit-registration-admin-any-outcome") },
              { value: SUCCEEDED, label: t("credit-registration-admin-call-succeeded") },
              { value: FAILED, label: t("credit-registration-admin-call-failed") },
            ]}
          />
        </div>
        <div className={controlCss}>
          <Select
            name="worker_name"
            control={control}
            label={t("credit-registration-admin-column-caller")}
            options={[
              { value: ANY, label: t("credit-registration-admin-any-caller") },
              ...(callsQuery.data?.worker_names ?? []).map((name) => ({
                value: name,
                label: name,
              })),
            ]}
          />
        </div>
        <div className={controlCss}>
          <TextField
            name="credit_registration_id"
            control={control}
            label={t("label-credit-registration-registration")}
            description={t("credit-registration-admin-search-by-registration-note")}
          />
        </div>
      </form>
      <QueryResult query={callsQuery} refreshIndicator={QUIET_REFRESH}>
        {(page) => (
          <>
            {/* Only where the pager below is absent: it renders nothing under two pages, and its
                own "showing x of y" states the same total more usefully when it is there. An
                empty table already says so in its own empty state. */}
            {page.total_pages < 2 && page.total_count > 0 && (
              <p className={metaCss}>
                {t("credit-registration-admin-call-count", { count: page.total_count })}
              </p>
            )}
            <Table
              caption={t("credit-registration-heading-api-calls")}
              responsive={TABLE_STACK}
              rowKey={(row) => row.id}
              rows={page.data}
              emptyState={t("credit-registration-admin-no-matching-calls")}
              columns={[
                {
                  id: COLUMN_ID.time,
                  header: t("label-time"),
                  meta: { minWidth: "8rem", nowrap: true },
                  cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.started_at} />,
                },
                {
                  id: COLUMN_ID.endpoint,
                  header: t("label-endpoint"),
                  meta: { minWidth: "11rem" },
                  cell: ({ row: { original: row } }) => (
                    <SuotarEndpointCell endpoint={row.endpoint} />
                  ),
                },
                {
                  id: COLUMN_ID.caller,
                  header: t("credit-registration-admin-column-caller"),
                  meta: { minWidth: "11rem", nowrap: true },
                  cell: ({ row: { original: row } }) => {
                    const { task, process } = splitWorkerName(row.worker_name)
                    return (
                      <span className={stackedCellCss}>
                        <code className={codeValueCss}>{task}</code>
                        {process && <span className={metaCss}>{process}</span>}
                      </span>
                    )
                  },
                },
                tookColumn<SuotarApiCallRow>(t),
                {
                  id: COLUMN_ID.status,
                  header: t("label-status"),
                  meta: { minWidth: "6rem" },
                  cell: ({ row: { original: row } }) => <CallStatusCell call={row} />,
                },
                ...itemCountColumns<SuotarApiCallRow>(t),
                {
                  id: COLUMN_ID.actions,
                  header: t("label-actions"),
                  meta: { minWidth: "7rem" },
                  cell: ({ row: { original: row } }) => (
                    <SuotarApiCallDetail suotarApiCallId={row.id} />
                  ),
                },
              ]}
            />
            <Pagination
              page={paginationInfo.page}
              totalPages={page.total_pages}
              onPageChange={paginationInfo.setPage}
              itemsPerPage={paginationInfo.limit}
              totalItems={page.total_count}
              onItemsPerPageChange={paginationInfo.setLimit}
            />
          </>
        )}
      </QueryResult>
      <Dialog
        open={linkedCallId !== undefined}
        onClose={() => applyParams({ [PARAM_CALL]: undefined })}
        size="wide"
        title={t("credit-registration-admin-show-stored-bodies")}
      >
        {linkedCallId && <SuotarApiCallBodies suotarApiCallId={linkedCallId} />}
      </Dialog>
    </SectionCard>
  )
}

export default ApiLogSection
