"use client"

import React from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { ALIGN_END } from "@/components/credit-registration/constants"
import type { Chapter, Page } from "@/generated/api/types.generated"
import type { ManagePageOrderAction } from "@/reducers/managePageOrderReducer"
import { Table } from "@/shared-module/components"

import PageRowActions, {
  MOVING_ALLOWED,
  MOVING_ALLOWED_ONLY_DOWN,
  MOVING_ALLOWED_ONLY_UP,
  MOVING_NOT_ALLOWED,
  type MovePolicy,
} from "./PageRowActions"

const COLUMN_ID = {
  TITLE: "title",
  URL_PATH: "urlPath",
  HIDDEN: "hidden",
  ACTIONS: "actions",
} as const

interface PagesTableProps {
  pages: Page[]
  chapter: Chapter | undefined
  pageOrderDispatch: React.Dispatch<ManagePageOrderAction>
  /** Null hides deletion, as for front pages. */
  onDeletePage: ((page: Page) => void) | null
  reload: () => void
  caption: string
}

function movePolicyAt(index: number, count: number): MovePolicy {
  if (count === 1) {
    return MOVING_NOT_ALLOWED
  }
  if (index === 0) {
    return MOVING_ALLOWED_ONLY_DOWN
  }
  if (index === count - 1) {
    return MOVING_ALLOWED_ONLY_UP
  }
  return MOVING_ALLOWED
}

const PagesTable: React.FC<PagesTableProps> = ({
  pages,
  chapter,
  pageOrderDispatch,
  onDeletePage,
  reload,
  caption,
}) => {
  const { t } = useTranslation()
  // Each chapter lists the same captions; the chapter name keeps the table regions distinct.
  const tableCaption = chapter
    ? t("table-caption-with-chapter", { caption, chapter: chapter.name })
    : caption
  return (
    <Table
      caption={tableCaption}
      rows={pages}
      rowKey={(page) => page.id}
      emptyState={null}
      columns={[
        {
          id: COLUMN_ID.TITLE,
          header: t("label-title"),
          cell: ({ row }) => row.original.title,
          meta: { grow: true },
        },
        {
          id: COLUMN_ID.URL_PATH,
          header: t("label-url-path"),
          cell: ({ row }) => row.original.url_path,
          meta: { grow: true },
        },
        {
          id: COLUMN_ID.HIDDEN,
          header: t("label-hidden"),
          cell: ({ row }) => (row.original.hidden ? t("yes") : ""),
        },
        {
          id: COLUMN_ID.ACTIONS,
          header: () => <VisuallyHidden>{t("label-actions")}</VisuallyHidden>,
          cell: ({ row: { original: page } }) => (
            <PageRowActions
              page={page}
              chapter={chapter}
              pageOrderDispatch={pageOrderDispatch}
              onDeletePage={onDeletePage === null ? null : () => onDeletePage(page)}
              moving={movePolicyAt(pages.indexOf(page), pages.length)}
              reload={reload}
            />
          ),
          meta: { align: ALIGN_END },
        },
      ]}
    />
  )
}

export default PagesTable
