"use client"

import { cx } from "@emotion/css"
import React, { useId, useState } from "react"
import { useTranslation } from "react-i18next"

import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import InlineParts from "@/components/credit-registration/InlineParts"
import ProblemGroup from "@/components/credit-registration/sisu/ProblemGroup"
import SisuCauseLine from "@/components/credit-registration/sisu/SisuCauseLine"
import SisuDataDialog from "@/components/credit-registration/sisu/SisuDataDialog"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type {
  BlockingProblem,
  CreditRegistrationAttentionDismissal,
  CreditRegistrationAttentionItem,
  CreditRegistrationAttentionPhaseRows,
  CreditRegistrationAttentionReactionCounts,
  CreditRegistrationBlockingProblemRows,
} from "@/generated/api/types.generated"
import { useTableRowVirtualizer } from "@/hooks/useTableRowVirtualizer"
import { formatUserName } from "@/hooks/useUserDetails"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import type { TableColumnDef } from "@/shared-module/components"
import {
  Disclosure,
  EmptyState,
  FilterChip,
  Link,
  QueryResult,
  SectionCard,
  Spinner,
  Table,
} from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, PLAIN_DISCLOSURE, QUIET_REFRESH, TABLE_STACK } from "../constants"
import {
  breakAnywhereCss,
  noteCss,
  proseCss,
  rowCss,
  sectionCardsCss,
  sectionCss,
  stackedCellCss,
  subsectionCss,
} from "../styles"
import { attentionReasonLabel } from "./adminCreditRegistrationCopy"
import { useCreditRegistrationAttentionItems } from "./adminCreditRegistrationHooks"
import {
  attentionPhaseAnchorId,
  auditForStudentHref,
  unitConfigurationHref,
  courseCodeHref,
  DISMISSED_RECENTLY_ANCHOR,
  phaseHref,
  RUNNING_LATE_ANCHOR,
} from "./adminLinks"
import AttentionRowActions from "./AttentionRowActions"
import { AttentionRowResultsProvider } from "./attentionRowResults"
import { booleanParam, bulkPickerHref } from "./bulkPicker"
import ManualLinkingEmailSendLines from "./ManualLinkingEmailSendLines"
import { moduleSubtitleParts } from "./moduleSubtitle"
import RegistrationNoteLines from "./RegistrationNoteLines"
import { registrationsListHref } from "./registrationsListUrl"
import { attentionItemStatusSubject, registrationStatusLines } from "./registrationStatus"
import StudentCell, { STUDENT_COLUMN_MIN_WIDTH } from "./StudentCell"
import { TIMELINE_PHASES, timelinePhaseLabel, timelineStepLabel } from "./timelineSteps"
import { useHashTarget, useOpenedByLink } from "./useHashTarget"
import { useQueryParamFilters } from "./useQueryParamFilters"

const ANSWER_UNCLEAR = "answer_unclear"

/**
 * What is wrong first, then what to do and whom it waits on. An unclear answer's next step is
 * advice, so its step name is what says what is wrong.
 */
const StatusCell: React.FC<{
  item: CreditRegistrationAttentionItem
  onOpenSisuData: () => void
}> = ({ item, onOpenSisuData }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const status = registrationStatusLines(t, attentionItemStatusSubject(item), null)
  const diagnosis =
    item.timeline_step === ANSWER_UNCLEAR ? timelineStepLabel(t, item.timeline_step) : null
  const [lead, ...notes] = [diagnosis, status.next, status.waitsOn].filter(Boolean)
  return (
    <span className={stackedCellCss}>
      <span>{lead}</span>
      {notes.map((line, index) => (
        <span key={index} className={noteCss}>
          {line}
        </span>
      ))}
      <SisuCauseLine cause={item.sisu_cause} onOpen={onOpenSisuData} />
    </span>
  )
}

const CourseCell: React.FC<{ item: CreditRegistrationAttentionItem }> = ({ item }) => (
  <span className={stackedCellCss}>
    <span className={breakAnywhereCss}>{item.course_name}</span>
    <InlineParts
      className={noteCss}
      parts={moduleSubtitleParts(item.course_module_name, item.uh_course_code)}
    />
  </span>
)

/** The rows of one section, with their actions unless `hasActions` is off. */
const AttentionItemsTable: React.FC<{
  items: CreditRegistrationAttentionItem[]
  labelledBy: string
  hasActions?: boolean
}> = ({ items, labelledBy, hasActions = true }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  // Kept after closing so the dialog can animate out.
  const [sisuDataItem, setSisuDataItem] = useState<CreditRegistrationAttentionItem | null>(null)
  const [isSisuDataOpen, setIsSisuDataOpen] = useState(false)
  const openSisuData = (item: CreditRegistrationAttentionItem) => {
    setSisuDataItem(item)
    setIsSisuDataOpen(true)
  }
  const columns: TableColumnDef<CreditRegistrationAttentionItem>[] = [
    {
      id: COLUMN_ID.student,
      header: t("label-student"),
      meta: { grow: 1, minWidth: STUDENT_COLUMN_MIN_WIDTH },
      cell: ({ row: { original: row } }) => (
        <span className={stackedCellCss}>
          <StudentCell row={row} href={creditRegistrationItemRoute(row.credit_registration_id)} />
          <ManualLinkingEmailSendLines
            sends={row.manual_linking_email_sends}
            variant="registration"
          />
          <RegistrationNoteLines notes={row.notes} />
        </span>
      ),
    },
    {
      id: COLUMN_ID.course,
      header: t("label-course"),
      meta: { grow: 1, minWidth: "11rem" },
      cell: ({ row: { original: row } }) => <CourseCell item={row} />,
    },
    {
      id: COLUMN_ID.status,
      header: t("label-status"),
      meta: { grow: 2, minWidth: "16rem" },
      cell: ({ row: { original: row } }) => (
        <StatusCell item={row} onOpenSisuData={() => openSisuData(row)} />
      ),
    },
    {
      id: COLUMN_ID.creditRegistrationInPhaseSince,
      header: t("label-credit-registration-in-phase-since"),
      meta: { minWidth: "7rem", nowrap: true },
      cell: ({ row: { original: row } }) => <ZonedTimestamp at={row.phase_started_at} />,
    },
    ...(hasActions
      ? ([
          {
            id: COLUMN_ID.actions,
            header: t("label-actions"),
            meta: { minWidth: "14rem" },
            cell: ({ row: { original: row } }) => (
              <AttentionRowActions item={row} onOpenSisuData={() => openSisuData(row)} />
            ),
          },
        ] satisfies TableColumnDef<CreditRegistrationAttentionItem>[])
      : []),
  ]
  return (
    <>
      <Table
        labelledBy={labelledBy}
        responsive={TABLE_STACK}
        rowKey={(row) => row.credit_registration_id}
        rows={items}
        columns={columns}
        useRowVirtualizer={useTableRowVirtualizer}
      />
      {sisuDataItem && (
        <SisuDataDialog
          item={sisuDataItem}
          open={isSisuDataOpen}
          onClose={() => setIsSisuDataOpen(false)}
        />
      )}
    </>
  )
}

/** Opens the System tab's bulk picker narrowed to exactly this section's rows. */
const SelectTheseRowsLink: React.FC<{ href: string }> = ({ href }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <p className={noteCss}>
      <Link href={href} prefetch={false}>
        {t("credit-registration-admin-select-these-rows")}
      </Link>
    </p>
  )
}

/** The sentence naming a blocking problem, and where it is looked at. */
const BlockingProblemLine: React.FC<{
  problem: BlockingProblem
  items: CreditRegistrationAttentionItem[]
}> = ({ problem, items }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  switch (problem.kind) {
    case "processing_phase_stopped":
      return (
        <p className={proseCss}>
          {t("credit-registration-admin-problem-phase-stopped", { phase: problem.subject })}{" "}
          <Link href={phaseHref(problem.subject)}>
            {t("credit-registration-admin-problem-see-phase")}
          </Link>
        </p>
      )
    case "course_code_failing":
      return (
        <p className={proseCss}>
          {t("credit-registration-admin-problem-course-code-failing", { code: problem.subject })}{" "}
          <Link href={courseCodeHref(problem.subject)}>
            {t("credit-registration-admin-problem-see-course-code")}
          </Link>
        </p>
      )
    case "module_misconfigured": {
      const [first] = items
      return (
        <p className={proseCss}>
          {t("credit-registration-admin-problem-module-misconfigured", {
            course: first
              ? first.course_module_name
                ? t("credit-registration-course-and-module", {
                    course: first.course_name,
                    module: first.course_module_name,
                  })
                : first.course_name
              : problem.subject,
          })}{" "}
          {first && (
            <Link href={unitConfigurationHref(first.course_id)}>
              {t("credit-registration-admin-problem-open-module-settings")}
            </Link>
          )}
        </p>
      )
    }
    case "sisu_course_setup":
      // The backend always attaches the problem to this kind; `ProblemGroup` shows it instead.
      return null
  }
}

const BlockingProblemGroup: React.FC<{
  group: CreditRegistrationBlockingProblemRows
  reacted: boolean | undefined
}> = ({ group, reacted }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const sisuProblem = group.problem.sisu_setup_problem
  if (group.problem.kind === "sisu_course_setup" && sisuProblem) {
    return (
      <ProblemGroup
        problem={sisuProblem}
        courseCode={group.problem.subject}
        registrationCount={group.items.length}
        courseOrTargetId={group.items[0]?.course_or_target_id ?? null}
      >
        <SelectTheseRowsLink
          href={bulkPickerHref({
            needsAttention: true,
            sisuCheck: sisuProblem.check_id,
            sisuCourseCode: group.problem.subject,
            ...omitUndefined({ reacted }),
          })}
        />
        <Disclosure
          title={<span id={headingId}>{t("credit-registration-sisu-registrations")}</span>}
          variant={PLAIN_DISCLOSURE}
        >
          <AttentionItemsTable items={group.items} labelledBy={headingId} hasActions={false} />
        </Disclosure>
      </ProblemGroup>
    )
  }
  return (
    <div className={subsectionCss}>
      <BlockingProblemLine problem={group.problem} items={group.items} />
      <Disclosure
        title={
          <span id={headingId}>
            {t("credit-registration-admin-problem-holds-up", { count: group.items.length })}
          </span>
        }
        variant={PLAIN_DISCLOSURE}
      >
        <AttentionItemsTable items={group.items} labelledBy={headingId} hasActions={false} />
      </Disclosure>
    </div>
  )
}

/** Problems that hold up many registrations at once; their rows are not counted below. */
const BlockingProblemsSection: React.FC<{
  groups: CreditRegistrationBlockingProblemRows[]
  reacted: boolean | undefined
}> = ({ groups, reacted }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <SectionCard title={t("credit-registration-heading-blocking-problems")} titleId={headingId}>
      {groups.map((group) => (
        <BlockingProblemGroup
          key={`${group.problem.kind}:${group.problem.subject}:${group.problem.sisu_setup_problem?.check_id ?? ""}`}
          group={group}
          reacted={reacted}
        />
      ))}
    </SectionCard>
  )
}

const PhaseSection: React.FC<{
  rows: CreditRegistrationAttentionPhaseRows
  reacted: boolean | undefined
}> = ({ rows, reacted }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  return (
    <SectionCard
      id={attentionPhaseAnchorId(rows.phase)}
      title={t("credit-registration-admin-phase-with-count", {
        phase: timelinePhaseLabel(t, rows.phase),
        count: rows.items.length,
      })}
      titleId={headingId}
    >
      {rows.items.length === 0 ? (
        <EmptyState title={t("credit-registration-admin-nothing-needs-a-human")} />
      ) : (
        <>
          <SelectTheseRowsLink
            href={bulkPickerHref({
              needsAttention: true,
              phase: rows.phase,
              ...omitUndefined({ reacted }),
            })}
          />
          <AttentionItemsTable items={rows.items} labelledBy={headingId} />
        </>
      )}
    </SectionCard>
  )
}

const RunningLateSection: React.FC<{
  items: CreditRegistrationAttentionItem[]
  isOpen: boolean
}> = ({ items, isOpen }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const expansion = useOpenedByLink(isOpen)
  return (
    <SectionCard
      collapsible
      id={RUNNING_LATE_ANCHOR}
      title={t("credit-registration-heading-running-late")}
      titleId={headingId}
      meta={items.length}
      {...expansion}
    >
      <div className={sectionCss}>
        <p className={cx(noteCss, proseCss)}>{t("credit-registration-admin-running-late-note")}</p>
        <AttentionItemsTable items={items} labelledBy={headingId} />
      </div>
    </SectionCard>
  )
}

const DismissedRecentlySection: React.FC<{
  dismissals: CreditRegistrationAttentionDismissal[]
  isOpen: boolean
}> = ({ dismissals, isOpen }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const expansion = useOpenedByLink(isOpen)
  return (
    <SectionCard
      collapsible
      id={DISMISSED_RECENTLY_ANCHOR}
      title={t("credit-registration-heading-dismissed-recently")}
      titleId={headingId}
      meta={dismissals.length}
      {...expansion}
    >
      <Table
        labelledBy={headingId}
        responsive={TABLE_STACK}
        rowKey={(row) => `${row.credit_registration_id}:${row.dismissed_at}`}
        rows={dismissals}
        useRowVirtualizer={useTableRowVirtualizer}
        columns={[
          {
            id: COLUMN_ID.student,
            header: t("label-student"),
            meta: { grow: 1, minWidth: STUDENT_COLUMN_MIN_WIDTH },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <StudentCell
                  row={row}
                  href={creditRegistrationItemRoute(row.credit_registration_id)}
                />
                <span className={cx(noteCss, breakAnywhereCss)}>{row.course_name}</span>
              </span>
            ),
          },
          {
            id: COLUMN_ID.dismissedReasons,
            header: t("credit-registration-admin-column-dismissed-reasons"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                {row.dismissed_reasons.map((reason) => (
                  <span key={reason}>{attentionReasonLabel(t, reason)}</span>
                ))}
              </span>
            ),
          },
          {
            id: COLUMN_ID.reason,
            header: t("label-reason"),
            meta: { grow: 2, minWidth: "14rem" },
            cell: ({ row: { original: row } }) => row.reason,
          },
          {
            id: COLUMN_ID.dismissed,
            header: t("credit-registration-admin-column-dismissed"),
            meta: { minWidth: "10rem" },
            cell: ({ row: { original: row } }) => (
              <span className={stackedCellCss}>
                <span>
                  {formatUserName({
                    first_name: row.dismissed_by_first_name,
                    last_name: row.dismissed_by_last_name,
                  })}
                </span>
                <span className={noteCss}>
                  <ZonedTimestamp at={row.dismissed_at} />
                </span>
              </span>
            ),
          },
          {
            id: COLUMN_ID.actions,
            header: t("label-actions"),
            meta: { minWidth: "8rem" },
            cell: ({ row: { original: row } }) => (
              <Link href={auditForStudentHref(row.user_id)} prefetch={false}>
                {t("credit-registration-admin-see-in-audit-log")}
              </Link>
            ),
          },
        ]}
      />
    </SectionCard>
  )
}

const REACTED_PARAM = "reacted"

/** Narrows every list on the page to the rows someone has, or has not, reacted to. */
const ReactedFilter: React.FC<{
  counts: CreditRegistrationAttentionReactionCounts
  selected: boolean | undefined
  onSelect: (reacted: boolean | undefined) => void
  /** The rows of a new pick are on their way; the old ones stay up meanwhile. */
  isUpdating: boolean
}> = ({ counts, selected, onSelect, isUpdating }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (counts.reacted_count + counts.not_reacted_count === 0) {
    return null
  }
  const chip = (reacted: boolean, label: string, count: number) => (
    <FilterChip
      label={label}
      count={count}
      isSelected={selected === reacted}
      onChange={(isSelected) => onSelect(isSelected ? reacted : undefined)}
    />
  )
  return (
    <div className={stackedCellCss}>
      <div className={rowCss}>
        {chip(
          false,
          t("credit-registration-admin-filter-not-reacted-to"),
          counts.not_reacted_count,
        )}
        {chip(true, t("credit-registration-admin-filter-reacted-to"), counts.reacted_count)}
        {isUpdating && <Spinner size="sm" />}
      </div>
      <p className={noteCss}>{t("credit-registration-admin-filter-reacted-to-note")}</p>
    </div>
  )
}

/**
 * Everything that needs a person, one section per timeline phase, after the problems that hold up
 * many rows at once. Running late and recent dismissals follow, collapsed and not counted.
 */
const AttentionQueueSection: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const filters = useQueryParamFilters()
  const reacted = booleanParam(filters.param(REACTED_PARAM))
  const attentionQuery = useCreditRegistrationAttentionItems(omitUndefined({ reacted }))
  const hash = useHashTarget(attentionQuery.isSuccess)

  return (
    <AttentionRowResultsProvider>
      <QueryResult
        query={attentionQuery}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={sectionCardsCss}
      >
        {(attention) => {
          // A link to a phase with nothing in it still lands on that phase's heading.
          const phases = TIMELINE_PHASES.flatMap(
            (phase): CreditRegistrationAttentionPhaseRows[] => {
              const rows = attention.phases.find((candidate) => candidate.phase === phase)
              if (rows) {
                return [rows]
              }
              return hash === attentionPhaseAnchorId(phase) ? [{ phase, items: [] }] : []
            },
          )
          return (
            <>
              <ReactedFilter
                counts={attention.reaction_counts}
                selected={reacted}
                onSelect={(next) => filters.applyParams({ [REACTED_PARAM]: next?.toString() })}
                isUpdating={attentionQuery.isPlaceholderData}
              />
              {attention.total_count > 0 && (
                <p className={noteCss}>
                  <Link
                    href={registrationsListHref({ needsAttention: true, includeNotStarted: true })}
                  >
                    {t("credit-registration-admin-needs-attention-in-list", {
                      count: attention.total_count,
                    })}
                  </Link>
                </p>
              )}
              {attention.explained_by_problem.length > 0 && (
                <BlockingProblemsSection
                  groups={attention.explained_by_problem}
                  reacted={reacted}
                />
              )}
              {phases.length === 0 ? (
                <SectionCard>
                  <EmptyState
                    title={t(
                      reacted === undefined
                        ? "credit-registration-admin-nothing-needs-a-human"
                        : "credit-registration-admin-no-rows-match-filter",
                    )}
                  />
                </SectionCard>
              ) : (
                phases.map((rows) => (
                  <PhaseSection key={rows.phase} rows={rows} reacted={reacted} />
                ))
              )}
              {attention.running_late.length > 0 && (
                <RunningLateSection
                  items={attention.running_late}
                  isOpen={hash === RUNNING_LATE_ANCHOR}
                />
              )}
              {attention.dismissed_recently.length > 0 && (
                <DismissedRecentlySection
                  dismissals={attention.dismissed_recently}
                  isOpen={hash === DISMISSED_RECENTLY_ANCHOR}
                />
              )}
            </>
          )
        }}
      </QueryResult>
    </AttentionRowResultsProvider>
  )
}

export default AttentionQueueSection
