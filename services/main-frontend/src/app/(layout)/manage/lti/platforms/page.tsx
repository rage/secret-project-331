"use client"

import { useQuery } from "@tanstack/react-query"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import SendingState from "@/components/lti/health/SendingState"
import { platformStatus } from "@/components/lti/registrations/formValues"
import usePlatformStatusLabel from "@/components/lti/registrations/usePlatformStatusLabel"
import { rowCss, stackCss } from "@/components/lti/styles"
import { listLtiPlatformRegistrationsOptions } from "@/generated/api/@tanstack/react-query.generated"
import {
  manageLtiNewPlatformRoute,
  manageLtiPlatformRoute,
} from "@/shared-module/common/utils/ltiRoutes"
import { Link, QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  ISSUER: "issuer",
  STATE: "state",
  LAST_LAUNCH: "last_launch",
  REFUSED: "refused",
  SENDING: "sending",
} as const

/** Platforms that launch this app. */
export default function LtiPlatformsPage() {
  const { t } = useTranslation(LTI_NS)
  const statusLabel = usePlatformStatusLabel()
  const platforms = useQuery(listLtiPlatformRegistrationsOptions())

  return (
    <div className={stackCss}>
      <div className={rowCss}>
        <h1 className={pageTitleCss}>{t("nav-tab-platforms")}</h1>
        <Link href={manageLtiNewPlatformRoute()}>{t("registration-add-platform")}</Link>
      </div>
      <QueryResult query={platforms} emptyFallback={<p>{t("registration-no-platforms")}</p>}>
        {(rows) => (
          <Table
            caption={t("nav-tab-platforms")}
            rows={rows}
            rowKey={(row) => row.id}
            columns={[
              {
                id: COLUMN_ID.NAME,
                header: t("registration-name"),
                cell: ({ row: { original } }) => (
                  <Link href={manageLtiPlatformRoute(original.id)}>{original.name}</Link>
                ),
              },
              {
                id: COLUMN_ID.ISSUER,
                header: t("registration-issuer"),
                cell: ({ row: { original } }) => original.issuer,
              },
              {
                id: COLUMN_ID.STATE,
                header: t("common-state"),
                cell: ({ row: { original } }) => statusLabel(platformStatus(original)),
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
              {
                id: COLUMN_ID.SENDING,
                header: t("health-sending"),
                cell: ({ row: { original } }) => <SendingState pause={original.sending_pause} />,
              },
            ]}
          />
        )}
      </QueryResult>
    </div>
  )
}
