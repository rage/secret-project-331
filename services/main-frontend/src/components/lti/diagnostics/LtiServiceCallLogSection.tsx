"use client"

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
  listLtiPlatformRegistrationsOptions,
  listLtiServiceCallsOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { Checkbox, Pagination, QueryResult, SectionCard, Select } from "@/shared-module/components"

import { filterFormCss } from "./filters"
import LtiServiceCallTable from "./LtiServiceCallTable"

const ROWS_PER_PAGE = 50

const PARAM_REGISTRATION_ID = "registration_id"
const PARAM_ONLY_FAILED = "only_failed"
const ON = "true"

interface FilterFields {
  registration_id: string
  only_failed: boolean
}

const FILTER_FIELDS: FilterFieldDescriptor<FilterFields>[] = [
  selectFilterField(PARAM_REGISTRATION_ID, "registration_id"),
  {
    param: PARAM_ONLY_FAILED,
    field: "only_failed",
    fromParam: (raw) => raw === ON,
    toParam: (value) => (value ? ON : undefined),
  },
]

const LtiServiceCallLogSection: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const { control, paginationInfo, query } = useFilteredAdminQuery(
    FILTER_FIELDS,
    ({ param }, pagination) => {
      const registrationId = param(PARAM_REGISTRATION_ID)
      return {
        page: pagination.page,
        limit: pagination.limit,
        only_failed: param(PARAM_ONLY_FAILED) === ON,
        ...includeIf(registrationId, { registration_id: registrationId }),
      }
    },
    { rowsPerPage: ROWS_PER_PAGE },
  )
  const callsQuery = useQuery({
    ...listLtiServiceCallsOptions({ query }),
    placeholderData: keepPreviousData,
  })
  const platforms = useQuery(listLtiPlatformRegistrationsOptions())

  return (
    <SectionCard title={t("diagnostics-service-calls")}>
      <div className={filterFormCss}>
        <Select
          name="registration_id"
          control={control}
          label={t("diagnostics-registration")}
          options={[
            { value: "", label: t("diagnostics-any") },
            ...(platforms.data ?? []).map(({ id, name }) => ({ value: id, label: name })),
          ]}
        />
        <Checkbox name="only_failed" control={control} label={t("diagnostics-only-failed")} />
      </div>
      <QueryResult query={callsQuery}>
        {(page) => (
          <>
            <LtiServiceCallTable calls={page.data} caption={t("diagnostics-service-calls")} />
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

export default LtiServiceCallLogSection
