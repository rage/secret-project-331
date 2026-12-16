"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { useStatusServices } from "@/hooks/useStatusServices"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  CLUSTER_IP: "clusterIp",
  PORTS: "ports",
} as const

const StatusServices: React.FC = () => {
  const { t } = useTranslation()
  const servicesQuery = useStatusServices()

  return (
    <QueryResult query={servicesQuery} emptyFallback={<p>{t("status-no-services-found")}</p>}>
      {(services) => (
        <Table
          caption={t("status-services")}
          rows={services}
          rowKey={(service) => service.name}
          className={css`
            margin-top: 1rem;
          `}
          columns={[
            { id: COLUMN_ID.NAME, header: t("status-name"), cell: ({ row }) => row.original.name },
            {
              id: COLUMN_ID.CLUSTER_IP,
              header: t("status-cluster-ip"),
              cell: ({ row }) => row.original.cluster_ip || t("status-none"),
            },
            {
              id: COLUMN_ID.PORTS,
              header: t("status-ports"),
              cell: ({ row }) =>
                row.original.ports.length > 0
                  ? row.original.ports
                      .map(
                        (p) =>
                          `${p.port}${p.target_port ? `:${p.target_port}` : ""}${p.protocol ? `/${p.protocol}` : ""}`,
                      )
                      .join(", ")
                  : t("status-none"),
            },
          ]}
        />
      )}
    </QueryResult>
  )
}

export default StatusServices
