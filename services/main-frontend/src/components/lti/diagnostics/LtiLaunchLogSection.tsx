"use client"

import { css } from "@emotion/css"
import { keepPreviousData, useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import {
  selectFilterField,
  useFilteredAdminQuery,
  type FilterFieldDescriptor,
} from "@/components/credit-registration/admin/useFilteredAdminQuery"
import { LTI_NS } from "@/components/lti/constants"
import {
  listLtiLaunchesOptions,
  listLtiPlatformRegistrationsOptions,
  listLtiToolRegistrationsOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import { includeIf } from "@/shared-module/common/utils/nullability"
import {
  Button,
  DateTimeLocalField,
  Pagination,
  QueryResult,
  SectionCard,
  Select,
  TextField,
} from "@/shared-module/components"

import { filterFormCss, textFilterFields, toUtc } from "./filters"
import { outcomeLabel, OUTCOMES } from "./labels"
import LtiLaunchTable from "./LtiLaunchTable"

const ROWS_PER_PAGE = 50

const PARAM_REGISTRATION_ID = "registration_id"
const PARAM_OUTCOME = "outcome"
const PARAM_CREATED_BEFORE = "created_before"
const PARAM_REFERENCE_ID = "reference_id"
const PARAM_USER_ID = "user_id"

const actionCss = css`
  align-self: end;
`

interface FilterFields {
  registration_id: string
  outcome: string
  created_before: string
  reference_id: string
  user_id: string
}

const FILTER_FIELDS: FilterFieldDescriptor<FilterFields>[] = [
  selectFilterField(PARAM_REGISTRATION_ID, "registration_id"),
  selectFilterField(PARAM_OUTCOME, "outcome"),
  selectFilterField(PARAM_CREATED_BEFORE, "created_before"),
]

/** Free text, applied on submit. */
const TEXT_FILTERS = [PARAM_REFERENCE_ID, PARAM_USER_ID] as const

const LtiLaunchLogSection: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const { control, handleSubmit, applyParams, clearFilters, paginationInfo, query } =
    useFilteredAdminQuery(
      FILTER_FIELDS,
      ({ param }, pagination) => {
        const registrationId = param(PARAM_REGISTRATION_ID)
        const outcome = OUTCOMES.find((known) => known === param(PARAM_OUTCOME))
        const before = toUtc(param(PARAM_CREATED_BEFORE))
        const referenceId = param(PARAM_REFERENCE_ID)
        const userId = param(PARAM_USER_ID)
        return {
          page: pagination.page,
          limit: pagination.limit,
          ...includeIf(registrationId, { registration_id: registrationId }),
          ...includeIf(outcome, { outcome }),
          ...includeIf(before, { created_before: before }),
          ...includeIf(referenceId, { reference_id: referenceId }),
          ...includeIf(userId, { user_id: userId }),
        }
      },
      {
        rowsPerPage: ROWS_PER_PAGE,
        manualDefaults: textFilterFields(TEXT_FILTERS),
      },
    )
  const launchesQuery = useQuery({
    ...listLtiLaunchesOptions({ query }),
    placeholderData: keepPreviousData,
  })
  const platforms = useQuery(listLtiPlatformRegistrationsOptions())
  const tools = useQuery(listLtiToolRegistrationsOptions())
  const any = { value: "", label: t("diagnostics-any") }

  return (
    <SectionCard title={t("diagnostics-launches")}>
      <form
        className={filterFormCss}
        onSubmit={handleSubmit((fields) =>
          applyParams(Object.fromEntries(TEXT_FILTERS.map((name) => [name, fields[name].trim()]))),
        )}
      >
        <Select
          name="registration_id"
          control={control}
          label={t("diagnostics-registration")}
          options={[
            any,
            ...[...(platforms.data ?? []), ...(tools.data ?? [])].map(({ id, name }) => ({
              value: id,
              label: name,
            })),
          ]}
        />
        <Select
          name="outcome"
          control={control}
          label={t("diagnostics-outcome")}
          options={[
            any,
            ...OUTCOMES.map((outcome) => ({ value: outcome, label: outcomeLabel(t, outcome) })),
          ]}
        />
        <DateTimeLocalField
          name="created_before"
          control={control}
          label={t("diagnostics-before")}
        />
        <TextField name="reference_id" control={control} label={t("diagnostics-reference-id")} />
        <TextField name="user_id" control={control} label={t("diagnostics-user-id")} />
        <div className={actionCss}>
          <Button type="submit" variant="secondary">
            {t("diagnostics-search")}
          </Button>
          <Button variant="tertiary" onClick={() => clearFilters([...TEXT_FILTERS])}>
            {t("diagnostics-clear-filters")}
          </Button>
        </div>
      </form>
      <QueryResult query={launchesQuery}>
        {(page) => (
          <>
            <LtiLaunchTable launches={page.data} caption={t("diagnostics-launches")} />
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
    </SectionCard>
  )
}

export default LtiLaunchLogSection
