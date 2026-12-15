"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { getCourseMaterialGlossary } from "@/generated/course-material-api/sdk.generated"
import { QueryResult, Table } from "@/shared-module/components"

const COLUMN_ID = {
  TERM: "term",
  DEFINITION: "definition",
} as const

interface Props {
  courseId: string
}

const rootCss = css`
  display: grid;
  gap: var(--space-4);
  margin: 0 auto;
`

const Glossary: React.FC<React.PropsWithChildren<Props>> = ({ courseId }) => {
  const { t } = useTranslation()

  const glossary = useQuery({
    queryKey: [`glossary-${courseId}`],
    queryFn: () =>
      getCourseMaterialGlossary({
        path: {
          course_id: courseId,
        },
      }),
  })

  const renderGlossary = (data: NonNullable<typeof glossary.data>) => (
    <div className={rootCss}>
      <h2 className={pageTitleCss}>{t("glossary")}</h2>
      <Table
        caption={t("glossary")}
        rows={data.toSorted((a, b) => a.term.toLowerCase().localeCompare(b.term.toLowerCase()))}
        rowKey={(entry) => entry.id}
        columns={[
          {
            id: COLUMN_ID.TERM,
            header: t("term"),
            cell: ({ row }) => row.original.term,
            meta: { minWidth: "8rem" },
          },
          {
            id: COLUMN_ID.DEFINITION,
            header: t("definition"),
            cell: ({ row }) => row.original.definition,
            meta: { grow: 1 },
          },
        ]}
      />
    </div>
  )

  return (
    <QueryResult query={glossary} treatEmptyAsData>
      {(data) => renderGlossary(data)}
    </QueryResult>
  )
}

export default Glossary
