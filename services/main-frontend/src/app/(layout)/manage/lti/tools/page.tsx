"use client"

import { useQuery } from "@tanstack/react-query"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import useRegistrationStateLabel from "@/components/lti/registrations/useRegistrationStateLabel"
import { rowCss, stackCss } from "@/components/lti/styles"
import { listLtiToolRegistrationsOptions } from "@/generated/api/@tanstack/react-query.generated"
import { manageLtiNewToolRoute, manageLtiToolRoute } from "@/shared-module/common/utils/ltiRoutes"
import { Link, QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  CLIENT_ID: "client_id",
  STATE: "state",
  LAST_LAUNCH: "last_launch",
  REFUSED: "refused",
} as const

/** External tools this app launches. */
export default function LtiToolsPage() {
  const { t } = useTranslation(LTI_NS)
  const stateLabel = useRegistrationStateLabel()
  const tools = useQuery(listLtiToolRegistrationsOptions())

  return (
    <div className={stackCss}>
      <div className={rowCss}>
        <h1 className={pageTitleCss}>{t("nav-tab-tools")}</h1>
        <Link href={manageLtiNewToolRoute()}>{t("registration-add-tool")}</Link>
      </div>
      <QueryResult query={tools} emptyFallback={<p>{t("registration-no-tools")}</p>}>
        {(rows) => (
          <Table
            caption={t("nav-tab-tools")}
            rows={rows}
            rowKey={(row) => row.id}
            columns={[
              {
                id: COLUMN_ID.NAME,
                header: t("registration-name"),
                cell: ({ row: { original } }) => (
                  <Link href={manageLtiToolRoute(original.id)}>{original.name}</Link>
                ),
              },
              {
                id: COLUMN_ID.CLIENT_ID,
                header: t("registration-client-id"),
                cell: ({ row: { original } }) => original.client_id,
              },
              {
                id: COLUMN_ID.STATE,
                header: t("common-state"),
                cell: ({ row: { original } }) => stateLabel(original.state),
              },
              {
                id: COLUMN_ID.LAST_LAUNCH,
                header: t("diagnostics-last-successful-launch"),
                cell: ({ row: { original } }) => (
                  <ZonedTimestamp at={original.launches.last_succeeded_at} />
                ),
              },
              {
                id: COLUMN_ID.REFUSED,
                header: t("diagnostics-refused-launches-day"),
                cell: ({ row: { original } }) => original.launches.refused_last_day,
              },
            ]}
          />
        )}
      </QueryResult>
    </div>
  )
}
