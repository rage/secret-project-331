// ProgressTab.tsx
"use client"

import { css } from "@emotion/css"
import type { ColumnDef } from "@tanstack/react-table"
import { CheckCircle, XmarkCircle } from "@vectopus/atlas-icons-react"
import type { TFunction } from "i18next"
import React, { useDeferredValue, useMemo } from "react"
import { useTranslation } from "react-i18next"

import type {
  ChapterUnlockRule,
  UserChapterRequirementStatus,
} from "@/generated/api/types.generated"
import { baseTheme } from "@/shared-module/common/styles"
import { LoadingRegion, ErrorNotice } from "@/shared-module/components"
import type { TeacherChapterLockStatus } from "@/utils/chapterLockingStatus"
import { getTeacherChapterLockLabel } from "@/utils/chapterLockingStatus"
import { roundPoints } from "@/utils/completionThresholds"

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
import { StaleTableWrapper } from "./StaleTableWrapper"
import { STUDENT_PILL_CHROME_PX, StudentPillCell, studentPillText } from "./StudentPillCell"

type ChapterCellKey = `ch_${string}_${"points" | "attempts"}`

type ProgressRow = {
  user_id: string
  student: string
  first_name?: string | null | undefined
  last_name?: string | null | undefined
  email?: string | null | undefined
  total_points: number
  total_attempted: number
} & Partial<Record<ChapterCellKey, number>>

const NOT_OPEN_STATUS: TeacherChapterLockStatus = "not_unlocked_yet"
const MARKER_ICON_SIZE = 14
const MARKER_ICON_GAP_PX = 4
const MARKER_LIST_SPACING_PX = 16
/**
 * Room for two markers' icons, the space after each icon and the list's margin and gap, which
 * text measurement can't see. A narrower estimate clips the cell's markers.
 */
const MARKERS_EXTRA_PX = 2 * (MARKER_ICON_SIZE + 2 * MARKER_ICON_GAP_PX) + MARKER_LIST_SPACING_PX

interface ChapterLock {
  status: TeacherChapterLockStatus
  lockedByTeacher: boolean
}

interface RequirementMarker {
  isMet: boolean
  text: string
}

/** What a chapter asks of the student and whether they meet it, for the points cell. */
const requirementMarkersOf = (
  t: TFunction,
  requirement: UserChapterRequirementStatus | undefined,
): RequirementMarker[] => {
  if (!requirement) {
    return []
  }
  const markers: RequirementMarker[] = []
  if (requirement.has_completion_requirement) {
    markers.push({
      isMet: requirement.meets_completion_requirement,
      text: requirement.meets_completion_requirement
        ? t("chapter-completion-requirement-met")
        : t("chapter-completion-requirement-not-met"),
    })
  }
  if (requirement.has_unlock_requirement) {
    markers.push({
      isMet: requirement.meets_unlock_requirement,
      text: requirement.meets_unlock_requirement
        ? t("chapter-unlock-requirement-met")
        : t("chapter-unlock-requirement-not-met"),
    })
  }
  return markers
}

/** The lock status under the course's rule: in opening by points, no status row is not open yet. */
const effectiveLockStatus = (
  rule: ChapterUnlockRule,
  lock: ChapterLock | undefined,
): TeacherChapterLockStatus | undefined =>
  lock === undefined && rule === "points_in_previous" ? NOT_OPEN_STATUS : lock?.status

/** The lock status as the course's rule words it. */
const chapterLockLabel = (
  t: TFunction,
  rule: ChapterUnlockRule,
  lock: ChapterLock | undefined,
): string => {
  const status = effectiveLockStatus(rule, lock)
  let label = getTeacherChapterLockLabel(t, status)
  if (rule === "points_in_previous" && status === "not_unlocked_yet") {
    label = t("chapter-status-not-open-yet")
  } else if (rule === "points_in_previous" && status === "unlocked") {
    label = t("chapter-status-open")
  }
  return lock?.lockedByTeacher ? t("chapter-status-closed-by-teacher", { status: label }) : label
}

const markerListCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.5rem;
  margin-left: 0.5rem;
`

const markerCss = css`
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  white-space: nowrap;
`

const lockStatusColor = (status: TeacherChapterLockStatus | undefined) => {
  switch (status) {
    case "unlocked":
      return baseTheme.colors.green[700]
    case "completed_and_locked":
      return baseTheme.colors.blue[700]
    case "not_unlocked_yet":
      return baseTheme.colors.crimson[700]
    default:
      return baseTheme.colors.gray[600]
  }
}

export const ProgressTabContent: React.FC = () => {
  const { t } = useTranslation()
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
    const markersOf = (userId: string, chapterId: string) =>
      requirementMarkersOf(t, requirementByUserChapter[userId]?.[chapterId])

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
        const ptsMax = maxPointsByChapter[ch.id]
        const attMax = maxAttemptsByChapter[ch.id]
        // oxlint-disable-next-line i18next/no-literal-string
        const pointsKey: ChapterCellKey = `ch_${ch.id}_points`
        // oxlint-disable-next-line i18next/no-literal-string
        const attemptsKey: ChapterCellKey = `ch_${ch.id}_attempts`
        return {
          header: `${ch.name ?? "-"}`,
          columns: [
            {
              header: `${t("points")} /${ptsMax ?? "0"}`,
              accessorKey: pointsKey,
              enableSorting: false,
              meta: {
                measureValue: (row: ProgressRow) =>
                  [
                    String(row[pointsKey] ?? 0),
                    ...markersOf(row.user_id, ch.id).map((marker) => marker.text),
                  ].join(" "),
                measureExtraPx: MARKERS_EXTRA_PX,
                measureMaxPx: MAX_COLUMN_WIDTH,
              },
              cell: ({ row }) => {
                const points = row.original[pointsKey] ?? 0
                const markers = markersOf(row.original.user_id, ch.id)
                if (markers.length === 0) {
                  return points
                }
                return (
                  <span>
                    {points}
                    <span className={markerListCss}>
                      {markers.map((marker) => (
                        <span key={marker.text} className={markerCss}>
                          {marker.isMet ? (
                            <CheckCircle
                              size={MARKER_ICON_SIZE}
                              color={baseTheme.colors.green[700]}
                              aria-hidden
                            />
                          ) : (
                            <XmarkCircle
                              size={MARKER_ICON_SIZE}
                              color={baseTheme.colors.crimson[700]}
                              aria-hidden
                            />
                          )}{" "}
                          {marker.text}
                        </span>
                      ))}
                    </span>
                  </span>
                )
              },
            },
            {
              header: `${t("attempts")} /${attMax ?? "0"}`,
              accessorKey: attemptsKey,
              enableSorting: false,
              meta: {
                measureValue: (row: ProgressRow) => {
                  const attempts = row[attemptsKey] ?? 0
                  if (chapter_locking_enabled !== true) {
                    return String(attempts)
                  }
                  const lock = lockByUserChapter[row.user_id]?.[ch.id]
                  return `${attempts} (${chapterLockLabel(t, chapter_unlock_rule, lock)})`
                },
              },
              cell: ({ row }) => {
                const attempts = row.original[attemptsKey] ?? 0
                if (chapter_locking_enabled !== true) {
                  return attempts
                }
                const lock = lockByUserChapter[row.original.user_id]?.[ch.id]
                const status = effectiveLockStatus(chapter_unlock_rule, lock)
                return (
                  <span>
                    {attempts} (
                    <span
                      className={css`
                        color: ${lockStatusColor(status)};
                      `}
                    >
                      {chapterLockLabel(t, chapter_unlock_rule, lock)}
                    </span>
                    )
                  </span>
                )
              },
            },
          ],
        }
      }),
    ]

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
      const row: ProgressRow = {
        user_id: u.user_id,
        student: formatStudentName(u, t),
        first_name: u.first_name,
        last_name: u.last_name,
        email: u.email,
        total_points: totals.total_points,
        total_attempted: totals.total_attempted,
      }

      for (const ch of sortedChapters) {
        // oxlint-disable-next-line i18next/no-literal-string
        const pointsKey: ChapterCellKey = `ch_${ch.id}_points`
        // oxlint-disable-next-line i18next/no-literal-string
        const attemptsKey: ChapterCellKey = `ch_${ch.id}_attempts`
        const cell = byUserChapter[u.user_id]?.[ch.id]
        row[pointsKey] = cell ? cell.points : 0
        row[attemptsKey] = cell ? cell.attempts : 0
      }
      return row
    })

    return { allRows: rows, dynamicColumns: cols }
  }, [deferredStructureData, deferredDetailData, deferredIdentityRows, t])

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
      <StudentsTable
        columns={dynamicColumns}
        data={allRows}
        colorHeaders
        colorColumns
        colorHeaderUnderline
        progressMode
        sorting={sorting}
        onSortingChange={onSortingChange}
      />
    </StaleTableWrapper>
  )
}
