"use client"

import { css } from "@emotion/css"
import React, { useMemo, useState } from "react"
import { Trans, useTranslation } from "react-i18next"

import type {
  SisuCatalogCode,
  SisuDocumentKind,
  SisuRawDocument,
} from "@/generated/api/types.generated"
import type { TableColumnDef } from "@/shared-module/components"
import {
  createTableColumnHelper,
  Dialog,
  EmptyState,
  JsonViewer,
  QueryResult,
  RelativeTime,
  Table,
} from "@/shared-module/components"

import { COLUMN_ID } from "../columnIds"
import {
  CREDIT_REGISTRATION_NS,
  type CreditRegistrationTFunction,
  TIME_IN_TITLE,
} from "../constants"
import { translateKey, widenedLookup } from "../labelFrom"
import { DIALOG_WIDE } from "./sisuDisplay"
import { useSisuCodeDocuments } from "./sisuHooks"
import SisuLinks from "./SisuLinks"
import { sisuHeadingCss } from "./sisuStyles"
import { koriDocumentUrl } from "./sisuUrls"

const DOCUMENT_KIND_KEYS = {
  course_unit: "credit-registration-sisu-document-kind-course-unit",
  assessment_item: "credit-registration-sisu-document-kind-assessment-item",
  course_unit_realisation: "credit-registration-sisu-document-kind-realisation",
  open_university_product: "credit-registration-sisu-document-kind-open-university-product",
  person: "credit-registration-sisu-document-kind-person",
  organisation: "credit-registration-sisu-document-kind-organisation",
} as const satisfies Record<SisuDocumentKind, string>

const kindLabel = (t: CreditRegistrationTFunction, kind: SisuDocumentKind): string =>
  translateKey(t, widenedLookup(DOCUMENT_KIND_KEYS, kind) ?? kind)

// The panes scroll on their own, so the body needs a height of its own.
const panesCss = css`
  display: grid;
  height: min(70vh, 48rem);
  @media (min-width: 56rem) {
    grid-template-columns: minmax(18rem, 2fr) minmax(0, 3fr);
  }
`

const listPaneCss = css`
  min-width: 0;
  overflow: auto;
  padding: var(--space-3) var(--space-4);
  border-inline-end: 1px solid var(--border-subtle);
`

const documentPaneCss = css`
  display: grid;
  align-content: start;
  gap: var(--space-3);
  min-width: 0;
  overflow: auto;
  padding: var(--space-3) var(--space-4-5) var(--space-4-5);
`

const documentHeaderCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-2) var(--space-4);
`

const secondaryCss = css`
  color: var(--text-secondary);
  font-size: var(--font-size-1);
  font-weight: 400;
`

const metaCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-2) var(--space-3);
  color: var(--text-secondary);
  font-size: var(--font-size-1);
`

const selectButtonCss = css`
  margin: calc(var(--space-1) * -1) calc(var(--space-2) * -1);
  padding: var(--space-1) var(--space-2);
  border: 0;
  border-radius: var(--radius-1);
  background: none;
  color: inherit;
  font: inherit;
  text-align: start;
  overflow-wrap: anywhere;
  cursor: pointer;
  &:hover {
    background: var(--surface-hover);
  }
  &[aria-current="true"] {
    background: var(--surface-selected);
    font-weight: 500;
  }
  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`

const documentKey = (document: SisuRawDocument): string => `${document.kind}:${document.sisu_id}`

const isMissing = (document: SisuRawDocument): boolean =>
  document.document === null || document.document === undefined

interface RawSisuDataDialogProps {
  open: boolean
  onClose: () => void
  courseCode: string
  /** The code's last check, for how many documents it fetched and reused. */
  check: SisuCatalogCode | null | undefined
}

/**
 * The stored Sisu documents behind a course code's last check, as Kori returned them: a list on one
 * side, the picked document's JSON on the other. Loads only while open.
 */
const RawSisuDataDialog: React.FC<RawSisuDataDialogProps> = ({
  open,
  onClose,
  courseCode,
  check,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const documentsQuery = useSisuCodeDocuments(courseCode, open)
  const [selectedKey, setSelectedKey] = useState<string | null>(null)

  const columns = useMemo<TableColumnDef<SisuRawDocument>[]>(() => {
    const columnHelper = createTableColumnHelper<SisuRawDocument>()
    return [
      columnHelper.display({
        id: COLUMN_ID.kind,
        header: t("credit-registration-sisu-column-kind"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) => kindLabel(t, original.kind),
      }),
      columnHelper.display({
        id: COLUMN_ID.sisuId,
        header: t("credit-registration-sisu-column-sisu-id"),
        meta: { isRowHeader: true },
        cell: ({ row: { original }, table }) => {
          const rows = table.options.data
          const current = selectedKey ?? (rows[0] ? documentKey(rows[0]) : null)
          const key = documentKey(original)
          return (
            <button
              type="button"
              className={selectButtonCss}
              aria-current={key === current ? "true" : undefined}
              onClick={() => setSelectedKey(key)}
            >
              {original.sisu_id}
            </button>
          )
        },
      }),
      columnHelper.display({
        id: COLUMN_ID.fetched,
        header: t("credit-registration-sisu-column-fetched"),
        meta: { nowrap: true },
        cell: ({ row: { original } }) =>
          isMissing(original) ? (
            t("credit-registration-sisu-not-in-sisu")
          ) : (
            <RelativeTime at={original.fetched_at} absoluteTime={TIME_IN_TITLE} />
          ),
      }),
    ]
  }, [selectedKey, t])

  const documentCount = documentsQuery.data?.length
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size={DIALOG_WIDE}
      padding="none"
      title={t("credit-registration-sisu-raw-data-title", { code: courseCode })}
      description={
        documentCount === undefined
          ? undefined
          : t("credit-registration-sisu-raw-data-description", {
              count: documentCount,
              fetched: check?.documents_fetched_last_check ?? 0,
              reused: check?.documents_reused_last_check ?? 0,
            })
      }
    >
      <QueryResult query={documentsQuery}>
        {(documents) => {
          if (documents.length === 0) {
            return <EmptyState title={t("credit-registration-sisu-raw-data-empty")} />
          }
          const selected =
            documents.find((document) => documentKey(document) === selectedKey) ?? documents[0]
          const koriUrl = selected ? koriDocumentUrl(selected.kind, selected.sisu_id) : null
          return (
            <div className={panesCss}>
              <div className={listPaneCss}>
                <Table
                  caption={t("credit-registration-sisu-raw-data-documents")}
                  columns={columns}
                  rows={documents}
                  rowKey={documentKey}
                />
              </div>
              {selected && (
                <div className={documentPaneCss}>
                  <div className={documentHeaderCss}>
                    <h3 className={sisuHeadingCss}>
                      {kindLabel(t, selected.kind)}{" "}
                      <span className={secondaryCss}>{selected.sisu_id}</span>
                    </h3>
                    <span className={metaCss}>
                      <Trans
                        t={t}
                        i18nKey="credit-registration-sisu-fetched-at"
                        components={{
                          fetched: (
                            <RelativeTime at={selected.fetched_at} absoluteTime={TIME_IN_TITLE} />
                          ),
                        }}
                      />
                      <SisuLinks koriUrl={koriUrl} />
                    </span>
                  </div>
                  {isMissing(selected) ? (
                    <EmptyState title={t("credit-registration-sisu-raw-data-not-in-sisu")} />
                  ) : (
                    <JsonViewer
                      value={selected.document}
                      label={t("credit-registration-sisu-raw-data-json", {
                        kind: kindLabel(t, selected.kind),
                      })}
                    />
                  )}
                </div>
              )}
            </div>
          )
        }}
      </QueryResult>
    </Dialog>
  )
}

export default RawSisuDataDialog
