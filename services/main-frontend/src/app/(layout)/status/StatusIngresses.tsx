"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import { useStatusIngresses } from "@/hooks/useStatusIngresses"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  NAME: "name",
  CLASS_NAME: "className",
  HOSTS: "hosts",
  PATHS: "paths",
} as const

const StatusIngresses: React.FC = () => {
  const { t } = useTranslation()
  const ingressesQuery = useStatusIngresses()

  return (
    <QueryResult query={ingressesQuery} emptyFallback={<p>{t("status-no-ingresses-found")}</p>}>
      {(ingresses) => (
        <Table
          caption={t("status-ingresses")}
          rows={ingresses}
          rowKey={(ingress) => ingress.name}
          className={css`
            margin-top: 1rem;
          `}
          columns={[
            { id: COLUMN_ID.NAME, header: t("status-name"), cell: ({ row }) => row.original.name },
            {
              id: COLUMN_ID.CLASS_NAME,
              header: t("status-class"),
              cell: ({ row }) => row.original.class_name || "-",
            },
            {
              id: COLUMN_ID.HOSTS,
              header: t("status-hosts"),
              cell: ({ row }) =>
                row.original.hosts.length > 0 ? row.original.hosts.join(", ") : "-",
            },
            {
              id: COLUMN_ID.PATHS,
              header: t("status-paths"),
              cell: ({ row }) =>
                row.original.paths.length > 0 ? (
                  <ul
                    className={css`
                      margin: 0;
                      padding-left: 1.5rem;
                    `}
                  >
                    {row.original.paths.map((path, idx) => (
                      <li key={idx}>{path}</li>
                    ))}
                  </ul>
                ) : (
                  "-"
                ),
            },
          ]}
        />
      )}
    </QueryResult>
  )
}

export default StatusIngresses
