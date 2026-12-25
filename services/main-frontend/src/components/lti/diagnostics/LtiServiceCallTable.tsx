"use client"

import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import type { LtiServiceCallEntry } from "@/generated/api/types.generated"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import { Badge, Button, DescriptionList, Dialog, Link, Table } from "@/shared-module/components"

import { serviceLabel } from "./labels"
import { COLUMN, DASH } from "./tableConstants"

const CallStatus: React.FC<{ call: LtiServiceCallEntry }> = ({ call }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <Badge tone={call.succeeded ? "success" : "danger"}>
      {call.http_status ?? t("diagnostics-status-no-response")}
    </Badge>
  )
}

const CallDetail: React.FC<{ call: LtiServiceCallEntry }> = ({ call }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <DescriptionList
      items={[
        { label: t("diagnostics-time"), value: <ZonedTimestamp at={call.started_at} /> },
        { label: t("diagnostics-registration"), value: call.registration_name },
        { label: t("diagnostics-service"), value: serviceLabel(t, call.service) },
        {
          label: t("diagnostics-request"),
          value: <code className={codeValueCss}>{`${call.http_method} ${call.url}`}</code>,
        },
        { label: t("diagnostics-status"), value: <CallStatus call={call} /> },
        {
          label: t("diagnostics-duration"),
          value: t("diagnostics-duration-ms", { duration: call.duration_ms }),
        },
        ...(call.error_message
          ? [{ label: t("diagnostics-error-detail"), value: call.error_message }]
          : []),
        { label: t("diagnostics-delivery-id"), value: call.lti_score_id ?? DASH },
        {
          label: t("diagnostics-user-id"),
          value: call.user_id ? (
            <Link href={manageUserRoute(call.user_id)} prefetch={false}>
              {call.user_id}
            </Link>
          ) : (
            DASH
          ),
        },
      ]}
    />
  )
}

const LtiServiceCallTable: React.FC<{ calls: LtiServiceCallEntry[]; caption: string }> = ({
  calls,
  caption,
}) => {
  const { t } = useTranslation(LTI_NS)
  const [shown, setShown] = useState<LtiServiceCallEntry | null>(null)

  return (
    <>
      <Table
        caption={caption}
        responsive="stack"
        rowKey={(row) => row.id}
        rows={calls}
        emptyState={t("diagnostics-no-service-calls")}
        columns={[
          {
            id: COLUMN.time,
            header: t("diagnostics-time"),
            meta: { minWidth: "10rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.started_at} />,
          },
          {
            id: COLUMN.registration,
            header: t("diagnostics-registration"),
            cell: ({ row: { original: row } }) => row.registration_name,
          },
          {
            id: COLUMN.service,
            header: t("diagnostics-service"),
            cell: ({ row: { original: row } }) => serviceLabel(t, row.service),
          },
          {
            id: COLUMN.status,
            header: t("diagnostics-status"),
            cell: ({ row: { original: row } }) => <CallStatus call={row} />,
          },
          {
            id: COLUMN.details,
            header: t("diagnostics-details"),
            cell: ({ row: { original: row } }) => (
              <Button variant="tertiary" size="small" onClick={() => setShown(row)}>
                {t("diagnostics-show-details")}
              </Button>
            ),
          },
        ]}
      />
      <Dialog
        open={shown !== null}
        onClose={() => setShown(null)}
        size="wide"
        title={t("diagnostics-service-call-details")}
      >
        {shown && <CallDetail call={shown} />}
      </Dialog>
    </>
  )
}

export default LtiServiceCallTable
