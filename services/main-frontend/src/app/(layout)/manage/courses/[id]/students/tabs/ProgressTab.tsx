// ProgressTab.tsx
"use client"

import { css, cx } from "@emotion/css"
import type { ColumnDef } from "@tanstack/react-table"
import { BlockProhibited, CheckCircle, Clock, Padlock } from "@vectopus/atlas-icons-react"
import type { TFunction } from "i18next"
import React, { useDeferredValue, useMemo } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import type { UserChapterRequirementStatus } from "@/generated/api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { LoadingRegion, ErrorNotice } from "@/shared-module/components"
import { formatPoints, roundPoints } from "@/utils/completionThresholds"

import { MAX_COLUMN_WIDTH } from "../columnWidths"
import { useStudentsContext, useStudentsListParams, useStudentsSorting } from "../StudentsContext"
import {
  formatStudentName,
  PROGRESS_SORT_COLUMNS,
  useCourseStudentsIdentity,
  useCourseStudentsProgressDetail,
  useCourseStudentsProgressStructure,
} from "../studentsQueries"
import { StudentsTable } from "../StudentsTable"
import type { StudentsTableFeatures } from "../studentsTableFeatures"
import {
  type CellIcon,
  type ChapterCellText,
  type ChapterLock,
  describeChapterCell,
  isNotOpen,
} from "./chapterCellText"
import { StaleTableWrapper } from "./StaleTableWrapper"
import { STUDENT_PILL_CHROME_PX, StudentPillCell, studentPillText } from "./StudentPillCell"

interface ProgressRow {
  user_id: string
  student: string
  first_name?: string | null | undefined
  last_name?: string | null | undefined
  email?: string | null | undefined
  total_points: number
  total_attempted: number
}

const ICON_SIZE = 14
/** An icon and the gap after it, which text measurement can't see. */
const ICON_EXTRA_PX = ICON_SIZE + 4
const SPAN_ELEMENT = "span"

const cellLinesCss = css`
  display: grid;
  gap: 1px;
  line-height: 1.35;
`

const lineCss = css`
  display: flex;
  gap: 0.4rem;
  align-items: center;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
`

const secondaryLineCss = css`
  color: ${baseTheme.colors.gray[600]};
  font-size: 0.9em;
`

const markCss = css`
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;

  svg {
    flex: none;
  }
`

const CELL_ICON = {
  MET: "met",
  NOT_OPEN: "notOpen",
  CLOSED: "closed",
  IN_REVIEW: "inReview",
} as const satisfies Record<string, CellIcon>

const iconColors: Record<CellIcon, string> = {
  met: baseTheme.colors.green[700],
  inReview: baseTheme.colors.gray[600],
  notOpen: baseTheme.colors.blue[700],
  closed: baseTheme.colors.crimson[700],
}

const MarkIcon: React.FC<{ icon: CellIcon }> = ({ icon }) => {
  const Icon = { met: CheckCircle, inReview: Clock, notOpen: Padlock, closed: BlockProhibited }[
    icon
  ]
  return <Icon size={ICON_SIZE} color={iconColors[icon]} aria-hidden="true" />
}

/** A chapter cell: lines for the eye, one sentence for screen readers. */
const ChapterCell: React.FC<{ cell: ChapterCellText }> = ({ cell }) => (
  <>
    <span className={cellLinesCss} aria-hidden="true">
      {cell.lines.map((line, index) => (
        <span
          // oxlint-disable-next-line react/no-array-index-key -- lines have no identity but order
          key={index}
          className={cx(lineCss, index > 0 && secondaryLineCss)}
        >
          {line.text}
          {line.mark && (
            <span className={markCss}>
              {line.mark.icon && <MarkIcon icon={line.mark.icon} />}
              {line.mark.text}
            </span>
          )}
        </span>
      ))}
    </span>
    <VisuallyHidden elementType={SPAN_ELEMENT}>{cell.srText}</VisuallyHidden>
  </>
)

const legendCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 1.25rem;
  margin: 0 0 1rem;
  padding: 0;
  list-style: none;
  font-size: 0.875rem;
  color: ${baseTheme.colors.gray[700]};

  li {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
`

/** Says once what the marks in the chapter cells mean; screen readers get it in each cell. */
const ProgressLegend: React.FC = () => {
  const { t, i18n } = useTranslation()
  return (
    <div aria-hidden="true">
      <ul className={legendCss}>
        <li>{t("students-legend-intro")}</li>
        <li>
          <MarkIcon icon={CELL_ICON.MET} />
          {t("students-legend-met")}
        </li>
        <li>{t("students-legend-more", { example: formatPoints(0.9, i18n.language) })}</li>
        <li>{t("students-legend-not-met")}</li>
        <li>
          <MarkIcon icon={CELL_ICON.NOT_OPEN} />
          {t("students-cell-not-open")}
        </li>
        <li>
          <MarkIcon icon={CELL_ICON.CLOSED} />
          {t("students-cell-closed")}
        </li>
        <li>
          <MarkIcon icon={CELL_ICON.IN_REVIEW} />
          {t("students-legend-in-review")}
        </li>
      </ul>
    </div>
  )
}

const lineText = (line: { text: string | null; mark: { text: string } | null }): string =>
  [line.text, line.mark?.text].filter((part) => part !== null && part !== undefined).join(" ")

/** The chapter's points and thresholds, one per line, under its name. */
const thresholdLines = (
  t: TFunction,
  locale: string,
  pointsAvailable: number | undefined,
  requirement: UserChapterRequirementStatus | undefined,
  opensNextByPoints: boolean,
): string[] => {
  const lines = [
    t("students-chapter-points", {
      points: formatPoints(pointsAvailable ?? 0, locale),
      count: pointsAvailable ?? 0,
    }),
  ]
  const completion = requirement?.completion_points_required ?? null
  if (completion !== null) {
    lines.push(t("students-requirement-at", { points: formatPoints(completion, locale) }))
  }
  const unlock = requirement?.unlock_points_required ?? null
  if (opensNextByPoints && unlock !== null) {
    lines.push(t("students-opens-next-at", { points: formatPoints(unlock, locale) }))
  }
  return lines
}

export const ProgressTabContent: React.FC = () => {
  const { t, i18n } = useTranslation()
  const { courseId } = useStudentsContext()
  const params = useStudentsListParams(PROGRESS_SORT_COLUMNS)
  const { sorting, onSortingChange } = useStudentsSorting(PROGRESS_SORT_COLUMNS)

  const identityQuery = useCourseStudentsIdentity(courseId, params)
  const identityRows = useMemo(() => identityQuery.data?.data ?? [], [identityQuery.data])
  const userIds = useMemo(() => identityRows.map((r) => r.user_id), [identityRows])
  // Course-level structure is cached per course; only the per-user detail is keyed by the page.
  const structureQuery = useCourseStudentsProgressStructure(courseId)
  const detailQuery = useCourseStudentsProgressDetail(courseId, userIds)

  // Deferred *after* userIds/detailQuery are derived so a search/sort/page commit still fires the
  // detail request promptly -- only the expensive per-user/per-chapter aggregation below is
  // deprioritized.
  const deferredIdentityRows = useDeferredValue(identityRows)
  const deferredStructureData = useDeferredValue(structureQuery.data)
  const deferredDetailData = useDeferredValue(detailQuery.data)
  const isStale =
    deferredIdentityRows !== identityRows ||
    deferredStructureData !== structureQuery.data ||
    deferredDetailData !== detailQuery.data

  const { allRows, dynamicColumns } = useMemo(() => {
    const structure = deferredStructureData
    const detail = deferredDetailData
    if (!structure || !detail) {
      return {
        allRows: [] as ProgressRow[],
        dynamicColumns: [] as ColumnDef<StudentsTableFeatures, ProgressRow, unknown>[],
      }
    }

    const { chapters, chapter_availability, chapter_locking_enabled, chapter_unlock_rule } =
      structure
    const { user_chapter_progress, user_chapter_locking_statuses, user_chapter_requirements } =
      detail
    const chapterLockStatuses = user_chapter_locking_statuses ?? []

    const requirementByUserChapter: Record<
      string,
      Record<string, UserChapterRequirementStatus>
    > = {}
    for (const requirement of user_chapter_requirements ?? []) {
      const byChapter = (requirementByUserChapter[requirement.user_id] ??= {})
      byChapter[requirement.chapter_id] = requirement
    }
    // Thresholds are the same for every student, so any one row gives the chapter's.
    const requirementByChapter: Record<string, UserChapterRequirementStatus> = {}
    for (const requirement of user_chapter_requirements ?? []) {
      requirementByChapter[requirement.chapter_id] ??= requirement
    }

    // --- maxima lookups (per chapter, not per user)
    const maxPointsByChapter: Record<string, number | undefined> = {}
    const maxAttemptsByChapter: Record<string, number | undefined> = {}
    for (const ca of chapter_availability ?? []) {
      if (!ca?.chapter_id) {
        continue
      }
      if (typeof ca.points_available === "number") {
        maxPointsByChapter[ca.chapter_id] = ca.points_available
      }
      if (typeof ca.exercises_available === "number") {
        maxAttemptsByChapter[ca.chapter_id] = ca.exercises_available
      }
    }

    const sortedChapters = [...chapters].toSorted(
      (a, b) => (a.chapter_number ?? 0) - (b.chapter_number ?? 0),
    )

    const lockByUserChapter: Record<string, Record<string, ChapterLock>> = {}
    for (const lockStatus of chapterLockStatuses) {
      const uid = lockStatus.user_id
      if (!lockByUserChapter[uid]) {
        lockByUserChapter[uid] = {}
      }
      lockByUserChapter[uid][lockStatus.chapter_id] = {
        status: lockStatus.status,
        lockedByTeacher: lockStatus.locked_by_teacher,
      }
    }

    // --- columns: Student | Total | per-chapter with maxima in subheaders
    const cols: ColumnDef<StudentsTableFeatures, ProgressRow, unknown>[] = [
      {
        // oxlint-disable-next-line i18next/no-literal-string
        id: "last_name",
        header: t("label-student"),
        cell: ({ row }) => (
          <StudentPillCell
            userId={row.original.user_id}
            firstName={row.original.first_name}
            lastName={row.original.last_name}
            email={row.original.email}
          />
        ),
        meta: { measureValue: studentPillText, measureExtraPx: STUDENT_PILL_CHROME_PX },
      },
      {
        header: t("total"),
        columns: [
          // oxlint-disable-next-line i18next/no-literal-string
          { header: t("points"), accessorKey: "total_points" },
          {
            header: t("attempts"),
            // oxlint-disable-next-line i18next/no-literal-string
            accessorKey: "total_attempted",
            enableSorting: false,
          },
        ],
      },
      ...sortedChapters.map((ch): ColumnDef<StudentsTableFeatures, ProgressRow, unknown> => {
        const headerLines = thresholdLines(
          t,
          i18n.language,
          maxPointsByChapter[ch.id],
          requirementByChapter[ch.id],
          chapter_locking_enabled === true && chapter_unlock_rule === "points_in_previous",
        )
        return {
          header: t("chapter-chapter-number-chapter-name", {
            chapterNumber: ch.chapter_number,
            chapterName: ch.name ?? "-",
          }),
          columns: [
            {
              // oxlint-disable-next-line i18next/no-literal-string
              id: `ch_${ch.id}`,
              header: () => (
                <span className={cellLinesCss}>
                  {headerLines.map((line, index) => (
                    <span key={line} className={cx(lineCss, index > 0 && secondaryLineCss)}>
                      {line}
                    </span>
                  ))}
                </span>
              ),
              enableSorting: false,
              meta: {
                // The header's lines are not measured, so the widest of them stands in here.
                measureValue: (row: ProgressRow) =>
                  [...cellOf(row.user_id, ch.id).lines.map(lineText), ...headerLines].reduce(
                    (widest, line) => (line.length > widest.length ? line : widest),
                    "",
                  ),
                measureExtraPx: ICON_EXTRA_PX,
                measureMaxPx: MAX_COLUMN_WIDTH,
              },
              cell: ({ row }) => <ChapterCell cell={cellOf(row.original.user_id, ch.id)} />,
            },
          ],
        }
      }),
    ]

    const chapterNumberById = new Map(sortedChapters.map((ch) => [ch.id, ch.chapter_number]))
    const cellCache = new Map<string, ChapterCellText>()
    function cellOf(userId: string, chapterId: string): ChapterCellText {
      const cacheKey = `${userId}/${chapterId}`
      const cached = cellCache.get(cacheKey)
      if (cached) {
        return cached
      }
      const requirement = requirementByUserChapter[userId]?.[chapterId]
      const gatingId = requirement?.opens_after_chapter_id ?? null
      const gatingRequired =
        gatingId === null ? null : (requirementByChapter[gatingId]?.unlock_points_required ?? null)
      const cell = describeChapterCell(
        {
          points: byUserChapter[userId]?.[chapterId]?.points ?? 0,
          attempted: byUserChapter[userId]?.[chapterId]?.attempts ?? 0,
          exercisesTotal: maxAttemptsByChapter[chapterId] ?? 0,
          requirement,
          lock: lockByUserChapter[userId]?.[chapterId],
          gatingChapter:
            gatingId === null || gatingRequired === null
              ? null
              : {
                  number: chapterNumberById.get(gatingId) ?? 0,
                  points: byUserChapter[userId]?.[gatingId]?.points ?? 0,
                  required: gatingRequired,
                },
          isAfterFirstNotOpen: isAfterFirstNotOpen(userId, chapterId),
        },
        chapter_unlock_rule,
        chapter_locking_enabled === true,
        t,
        i18n.language,
      )
      cellCache.set(cacheKey, cell)
      return cell
    }
    function isAfterFirstNotOpen(userId: string, chapterId: string): boolean {
      if (chapter_locking_enabled !== true) {
        return false
      }
      for (const ch of sortedChapters) {
        if (ch.id === chapterId) {
          return false
        }
        const lock = lockByUserChapter[userId]?.[ch.id]
        if (!lock?.lockedByTeacher && isNotOpen(chapter_unlock_rule, lock)) {
          return true
        }
      }
      return false
    }

    // --- aggregate per-user, per-chapter
    const byUserChapter: Record<string, Record<string, { points: number; attempts: number }>> = {}
    for (const p of user_chapter_progress) {
      const uid = p.user_id
      const chId = p.chapter_id
      if (!byUserChapter[uid]) {
        byUserChapter[uid] = {}
      }
      byUserChapter[uid][chId] = {
        points: roundPoints(typeof p.points_obtained === "number" ? p.points_obtained : 0),
        attempts: typeof p.exercises_attempted === "number" ? p.exercises_attempted : 0,
      }
    }

    // --- totals from same source
    const totalsByUser: Record<string, { total_points: number; total_attempted: number }> = {}
    for (const [uid, chapterMap] of Object.entries(byUserChapter)) {
      let tp = 0
      let ta = 0
      for (const v of Object.values(chapterMap)) {
        tp += v.points
        ta += v.attempts
      }
      totalsByUser[uid] = { total_points: roundPoints(tp), total_attempted: ta }
    }

    // --- rows (identity provides the student list + order)
    const rows: ProgressRow[] = deferredIdentityRows.map((u) => {
      const totals = totalsByUser[u.user_id] ?? { total_points: 0, total_attempted: 0 }
      return {
        user_id: u.user_id,
        student: formatStudentName(u, t),
        first_name: u.first_name,
        last_name: u.last_name,
        email: u.email,
        total_points: totals.total_points,
        total_attempted: totals.total_attempted,
      }
    })

    return { allRows: rows, dynamicColumns: cols }
  }, [deferredStructureData, deferredDetailData, deferredIdentityRows, t, i18n.language])

  if (identityQuery.isError) {
    return <ErrorNotice error={identityQuery.error} />
  }
  if (structureQuery.isError) {
    return <ErrorNotice error={structureQuery.error} />
  }
  if (detailQuery.isError) {
    return <ErrorNotice error={detailQuery.error} />
  }
  if (
    identityQuery.isPending ||
    structureQuery.isPending ||
    (userIds.length > 0 && detailQuery.isLoading)
  ) {
    return <LoadingRegion />
  }

  return (
    <StaleTableWrapper isStale={isStale}>
      <ProgressLegend />
      <StudentsTable
        columns={dynamicColumns}
        data={allRows}
        colorHeaders
        colorColumns
        colorHeaderUnderline
        progressMode
        leavesPerChapter={1}
        sorting={sorting}
        onSortingChange={onSortingChange}
      />
    </StaleTableWrapper>
  )
}
