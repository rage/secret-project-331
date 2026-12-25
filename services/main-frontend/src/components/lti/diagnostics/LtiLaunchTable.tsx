"use client"

import type { TFunction } from "i18next"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import type { LtiLaunchEntry } from "@/generated/api/types.generated"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import {
  Badge,
  Button,
  CopyButton,
  DescriptionList,
  Dialog,
  JsonViewer,
  Link,
  Table,
} from "@/shared-module/components"

import { outcomeLabel, roleLabel } from "./labels"
import { COLUMN, DASH, OUTCOME_SUCCEEDED } from "./tableConstants"

/** A success without a message type is a change made here, such as an unlink. */
const messageType = (t: TFunction<"lti">, launch: LtiLaunchEntry) =>
  launch.message_type ??
  (launch.outcome === OUTCOME_SUCCEEDED ? t("diagnostics-account-event") : DASH)

const LaunchDetail: React.FC<{ launch: LtiLaunchEntry }> = ({ launch }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <DescriptionList
      items={[
        {
          label: t("diagnostics-reference-id"),
          value: <code className={codeValueCss}>{launch.id}</code>,
          aside: <CopyButton value={launch.id} label={t("diagnostics-copy-reference-id")} />,
        },
        { label: t("diagnostics-time"), value: <ZonedTimestamp at={launch.created_at} /> },
        { label: t("diagnostics-outcome"), value: outcomeLabel(t, launch.outcome) },
        ...(launch.error_code
          ? [
              {
                label: t("common-error-code"),
                value: <code className={codeValueCss}>{launch.error_code}</code>,
              },
            ]
          : []),
        ...(launch.error_detail
          ? [{ label: t("diagnostics-detail"), value: launch.error_detail }]
          : []),
        { label: t("diagnostics-role"), value: roleLabel(t, launch.role) },
        { label: t("diagnostics-registration"), value: launch.registration_name ?? DASH },
        { label: t("diagnostics-deployment"), value: launch.deployment_id ?? DASH },
        { label: t("diagnostics-message-type"), value: messageType(t, launch) },
        { label: t("diagnostics-target"), value: launch.target ?? DASH },
        {
          label: t("diagnostics-user-id"),
          value: launch.user_id ? (
            <Link href={manageUserRoute(launch.user_id)} prefetch={false}>
              {launch.user_id}
            </Link>
          ) : (
            DASH
          ),
        },
        {
          label: t("diagnostics-claims"),
          value: launch.claims ? (
            <JsonViewer value={launch.claims} label={t("diagnostics-claims")} maxHeight="20rem" />
          ) : (
            t("diagnostics-no-claims")
          ),
        },
      ]}
    />
  )
}

const LtiLaunchTable: React.FC<{ launches: LtiLaunchEntry[]; caption: string }> = ({
  launches,
  caption,
}) => {
  const { t } = useTranslation(LTI_NS)
  const [shown, setShown] = useState<LtiLaunchEntry | null>(null)

  return (
    <>
      <Table
        caption={caption}
        responsive="stack"
        rowKey={(row) => row.id}
        rows={launches}
        emptyState={t("diagnostics-no-launches")}
        columns={[
          {
            id: COLUMN.time,
            header: t("diagnostics-time"),
            meta: { minWidth: "10rem", nowrap: true },
            cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.created_at} />,
          },
          {
            id: COLUMN.registration,
            header: t("diagnostics-registration"),
            cell: ({ row: { original: row } }) => row.registration_name ?? DASH,
          },
          {
            id: COLUMN.messageType,
            header: t("diagnostics-message-type"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) => messageType(t, row),
          },
          {
            id: COLUMN.outcome,
            header: t("diagnostics-outcome"),
            cell: ({ row: { original: row } }) => (
              <Badge tone={row.outcome === OUTCOME_SUCCEEDED ? "success" : "danger"}>
                {outcomeLabel(t, row.outcome)}
              </Badge>
            ),
          },
          {
            id: COLUMN.error,
            header: t("common-error-code"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) =>
              row.error_code ? <code className={codeValueCss}>{row.error_code}</code> : DASH,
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
        title={t("diagnostics-launch-details")}
      >
        {shown && <LaunchDetail launch={shown} />}
      </Dialog>
    </>
  )
}

export default LtiLaunchTable
