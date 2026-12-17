"use client"

import { css } from "@emotion/css"
import React, { useEffect, useMemo, useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { adminRunLikelyIgnoringBatch } from "@/generated/api/sdk.generated"
import type {
  AdminLikelyIgnoringBatchGroup,
  MatchConfidence,
} from "@/generated/api/types.generated"
import { useTableRowVirtualizer } from "@/hooks/useTableRowVirtualizer"
import { formatUserName } from "@/hooks/useUserDetails"
import type { DialogAction, TableColumnDef } from "@/shared-module/components"
import {
  Button,
  Checkbox,
  DescriptionList,
  Dialog,
  ErrorNotice,
  FormSection,
  Infobox,
  Stepper,
  Switch,
  Table,
} from "@/shared-module/components"

import {
  ALIGN_END,
  BUTTON_PRIMARY,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  DENSITY_COMPACT,
  REASON_BESIDE,
  SINGLE_SELECTION,
  TONE,
} from "../constants"
import { StackedCell } from "../StackedCell"
import { noteCss } from "../styles"
import { useActionResult } from "../useActionResult"
import { formatZonedTimestamp } from "../ZonedTimestamp"
import { useInvalidateAttentionItems } from "./adminCreditRegistrationHooks"
import type { BatchRow, LevelCount } from "./likelyIgnoringBatch"
import {
  BATCH_COLUMN,
  BATCH_GROUPS,
  DEFAULT_MATCH_LEVEL,
  distinctCourseCount,
  GROUP_PREVIEW_ROWS,
  groupRows,
  levelCounts,
  MATCH_LEVELS,
  notEnrolledCount,
  planRun,
  RESULT_ROW,
  rowsAt,
  runTotals,
} from "./likelyIgnoringBatch"
import {
  batchGroupLabel,
  matchLevelDescription,
  matchLevelLabel,
  rowEvidenceLines,
} from "./likelyIgnoringBatchCopy"
import { useLikelyIgnoringBatchPreview } from "./likelyIgnoringBatchHooks"
import { candidateFullName } from "./linkingCandidate"

const SEVERAL_POSSIBLE: AdminLikelyIgnoringBatchGroup = "several_possible"
const HAND_CHECK: AdminLikelyIgnoringBatchGroup = "hand_check"

const STEP = { choose: 0, preview: 1, confirm: 2 } as const
type Step = (typeof STEP)[keyof typeof STEP]

interface Fields {
  level: MatchConfidence
  isMarkingNotEnrolled: boolean
  isUnderstood: boolean
}

const DEFAULT_FIELDS: Fields = {
  level: DEFAULT_MATCH_LEVEL,
  isMarkingNotEnrolled: true,
  isUnderstood: false,
}

const stackCss = css`
  display: grid;
  gap: var(--space-4);
`

const groupCss = css`
  display: grid;
  gap: var(--space-2);
`

const groupHeadingCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-3);
  align-items: baseline;
  margin: 0;
  font-size: var(--font-size-3);
`

const groupActionsCss = css`
  display: flex;
  justify-content: flex-start;
`

const LEVEL_COLUMN_MIN_WIDTH = "9rem"

/** One group of the preview: its first rows, and the rest on request. */
const GroupTable: React.FC<{
  group: AdminLikelyIgnoringBatchGroup
  rows: readonly BatchRow[]
}> = ({ group, rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isShowingAll, setIsShowingAll] = useState(false)
  const label = batchGroupLabel(t, group)
  const hiddenCount = rows.length - GROUP_PREVIEW_ROWS
  const shown = isShowingAll ? rows : rows.slice(0, GROUP_PREVIEW_ROWS)
  const isActedOn = group === "matched" || group === "not_enrolled"

  const columns: TableColumnDef<BatchRow>[] = [
    {
      id: BATCH_COLUMN.account,
      header: t("credit-registration-likely-ignoring-batch-column-account"),
      meta: { minWidth: "10rem" },
      cell: ({ row: { original: row } }) => (
        <StackedCell line={formatUserName(row)} note={row.masked_email} />
      ),
    },
    {
      id: BATCH_COLUMN.sisuPerson,
      header: t("credit-registration-likely-ignoring-batch-column-sisu-person"),
      meta: { minWidth: "10rem" },
      cell: ({ row: { original: row } }) =>
        group === "not_enrolled" ? (
          <span className={noteCss}>
            {t("credit-registration-likely-ignoring-batch-nobody-similar")}
          </span>
        ) : (
          <StackedCell
            line={candidateFullName({
              first_names: row.sisu_first_names,
              last_name: row.sisu_last_name,
            })}
            note={row.masked_sisu_address}
          />
        ),
    },
    {
      id: BATCH_COLUMN.course,
      header: t("credit-registration-likely-ignoring-batch-column-course"),
      cell: ({ row: { original: row } }) => row.course_code ?? row.course_name,
    },
    {
      id: BATCH_COLUMN.level,
      header: t("credit-registration-likely-ignoring-batch-column-level"),
      meta: { minWidth: LEVEL_COLUMN_MIN_WIDTH },
      cell: ({ row: { original: row } }) =>
        row.confidence ? (
          matchLevelLabel(t, row.confidence)
        ) : (
          <span className={noteCss}>
            {t("credit-registration-likely-ignoring-batch-level-none")}
          </span>
        ),
    },
    {
      id: BATCH_COLUMN.evidence,
      header: t("credit-registration-likely-ignoring-batch-column-evidence"),
      meta: { grow: true, minWidth: "12rem" },
      cell: ({ row: { original: row } }) => {
        const { evidence, note } = rowEvidenceLines(t, row)
        return <StackedCell line={evidence} note={note} />
      },
    },
  ]

  return (
    <div className={groupCss}>
      <h4 className={groupHeadingCss}>
        {label}
        <span className={noteCss}>
          {t(
            isActedOn
              ? "credit-registration-likely-ignoring-batch-group-count"
              : "credit-registration-likely-ignoring-batch-group-count-not-acted",
            { count: rows.length },
          )}
        </span>
      </h4>
      <Table
        caption={t("credit-registration-likely-ignoring-batch-table-caption", { group: label })}
        columns={columns}
        rows={[...shown]}
        rowKey={(row) => row.credit_registration_id}
        useRowVirtualizer={useTableRowVirtualizer}
        rowHover={false}
      />
      {hiddenCount > 0 && (
        <div className={groupActionsCss}>
          <Button
            variant={BUTTON_SECONDARY}
            size="medium"
            onPress={() => setIsShowingAll((current) => !current)}
          >
            {isShowingAll
              ? t("credit-registration-likely-ignoring-batch-show-fewer")
              : t("credit-registration-likely-ignoring-batch-show-all", { count: hiddenCount })}
          </Button>
        </div>
      )}
    </div>
  )
}

/** Table rows must be objects. */
interface LevelRow {
  level: MatchConfidence
}

const LEVEL_ROWS: LevelRow[] = MATCH_LEVELS.map((level) => ({ level }))

const LevelTable: React.FC<{
  counts: Record<MatchConfidence, LevelCount>
  value: MatchConfidence
  onChange: (level: MatchConfidence) => void
}> = ({ counts, value, onChange }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const columns: TableColumnDef<LevelRow>[] = [
    {
      id: BATCH_COLUMN.level,
      header: t("credit-registration-likely-ignoring-batch-column-level"),
      meta: { grow: true },
      cell: ({
        row: {
          original: { level },
        },
      }) => (
        <StackedCell
          line={<strong>{matchLevelLabel(t, level)}</strong>}
          note={matchLevelDescription(t, level)}
        />
      ),
    },
    {
      id: BATCH_COLUMN.matched,
      header: t("credit-registration-likely-ignoring-batch-column-matched"),
      meta: { align: ALIGN_END },
      cell: ({
        row: {
          original: { level },
        },
      }) => counts[level].matchedCount,
    },
    {
      id: BATCH_COLUMN.several,
      header: t("credit-registration-likely-ignoring-batch-column-several"),
      meta: { align: ALIGN_END },
      cell: ({
        row: {
          original: { level },
        },
      }) => counts[level].severalPossibleCount,
    },
  ]
  return (
    <Table
      caption={t("credit-registration-likely-ignoring-batch-levels-caption")}
      columns={columns}
      rows={LEVEL_ROWS}
      rowKey={(row) => row.level}
      rowHover={false}
      selection={{
        mode: SINGLE_SELECTION,
        selectedKeys: [value],
        onChange: (keys) => {
          const picked = MATCH_LEVELS.find((level) => keys.has(level))
          if (picked) {
            onChange(picked)
          }
        },
        rowLabel: (row) => matchLevelLabel(t, row.level),
      }}
    />
  )
}

interface Props {
  isOpen: boolean
  onClose: () => void
}

/**
 * The batch tool over students who pressed "I have enrolled" and still wait for a student number:
 * choose how sure a match must be, read what a run would do, and confirm. The server computes every
 * row again when the run starts and acts only on those that still qualify.
 */
const LikelyIgnoringBatchDialog: React.FC<Props> = ({ isOpen, onClose }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const invalidate = useInvalidateAttentionItems()
  const [step, setStep] = useState<Step>(STEP.choose)
  const { control, watch, setValue, reset } = useForm<Fields>({ defaultValues: DEFAULT_FIELDS })
  const { level, isMarkingNotEnrolled, isUnderstood } = watch()

  const previewQuery = useLikelyIgnoringBatchPreview(isOpen)
  const preview = previewQuery.data

  // A run is confirmed for one preview only.
  useEffect(() => {
    setValue("isUnderstood", false)
  }, [level, isMarkingNotEnrolled, setValue])

  const rows = useMemo(() => preview?.rows ?? [], [preview])
  const grouped = useMemo(
    () => groupRows(rowsAt(rows, level, isMarkingNotEnrolled)),
    [rows, level, isMarkingNotEnrolled],
  )
  const counts = useMemo(() => levelCounts(rows), [rows])
  const plan = useMemo(
    () => planRun(grouped, isMarkingNotEnrolled),
    [grouped, isMarkingNotEnrolled],
  )

  const { result, setResult, mutation } = useActionResult(
    () =>
      adminRunLikelyIgnoringBatch({
        body: {
          min_confidence: level,
          mark_not_enrolled: isMarkingNotEnrolled,
          rows: plan.rows,
        },
      }),
    () => {
      void invalidate()
    },
  )

  const close = () => {
    onClose()
    setStep(STEP.choose)
    setResult(null)
    reset(DEFAULT_FIELDS)
  }

  const courseCount = distinctCourseCount(rows)
  const codeCountText = t("credit-registration-likely-ignoring-batch-course-codes", {
    count: courseCount,
  })
  const fetchedAt = preview ? formatZonedTimestamp(new Date(preview.fetched_at)) : ""

  const levelName = matchLevelLabel(t, level)
  const levelFact =
    level === "same_address"
      ? levelName
      : t("credit-registration-likely-ignoring-batch-fact-level-or-stronger", { level: levelName })
  const notEnrolledFact = isMarkingNotEnrolled
    ? t("credit-registration-likely-ignoring-batch-fact-included")
    : t("credit-registration-likely-ignoring-batch-fact-not-included")

  const stepStates = [
    { label: t("credit-registration-likely-ignoring-batch-step-choose"), answer: levelName },
    {
      label: t("credit-registration-likely-ignoring-batch-step-preview"),
      answer: t("credit-registration-likely-ignoring-batch-step-preview-answer", {
        count: plan.rows.length,
      }),
    },
    { label: t("credit-registration-likely-ignoring-batch-step-confirm") },
  ]

  const chooseStep = preview && (
    <>
      <FormSection
        title={t("credit-registration-likely-ignoring-batch-level-heading")}
        description={t("credit-registration-likely-ignoring-batch-level-description", {
          time: fetchedAt,
          courses: codeCountText,
        })}
      >
        <div className={stackCss}>
          <LevelTable
            counts={counts}
            value={level}
            onChange={(picked) => setValue("level", picked)}
          />
          <Infobox
            tone={TONE.NEUTRAL}
            heading={t("credit-registration-likely-ignoring-batch-rules-heading")}
          >
            <ul>
              <li>{t("credit-registration-likely-ignoring-batch-rule-enrolled")}</li>
              <li>{t("credit-registration-likely-ignoring-batch-rule-not-linked")}</li>
              <li>{t("credit-registration-likely-ignoring-batch-rule-unique")}</li>
            </ul>
            <p className={noteCss}>{t("credit-registration-likely-ignoring-batch-rules-note")}</p>
          </Infobox>
        </div>
      </FormSection>
      <FormSection title={t("credit-registration-likely-ignoring-batch-not-enrolled-heading")}>
        <Switch<Fields>
          name="isMarkingNotEnrolled"
          control={control}
          label={t("credit-registration-likely-ignoring-batch-not-enrolled-switch", {
            count: notEnrolledCount(rows),
          })}
          description={t("credit-registration-likely-ignoring-batch-not-enrolled-description")}
        />
      </FormSection>
    </>
  )

  const levelFacts = [
    { label: t("credit-registration-likely-ignoring-batch-fact-level"), value: levelFact },
    {
      label: t("credit-registration-likely-ignoring-batch-fact-not-enrolled"),
      value: notEnrolledFact,
    },
  ]

  const previewStep = preview && (
    <FormSection title={t("credit-registration-likely-ignoring-batch-preview-heading")}>
      <div className={stackCss}>
        <DescriptionList
          items={[
            ...levelFacts,
            {
              label: t("credit-registration-likely-ignoring-batch-fact-lists"),
              value: t("credit-registration-likely-ignoring-batch-fact-lists-value", {
                time: fetchedAt,
                courses: codeCountText,
              }),
            },
          ]}
        />
        {BATCH_GROUPS.filter((group) => grouped[group].length > 0).map((group) => (
          <GroupTable key={group} group={group} rows={grouped[group]} />
        ))}
        <p className={noteCss}>{t("credit-registration-likely-ignoring-batch-nothing-changed")}</p>
      </div>
    </FormSection>
  )

  const resultRows = [
    {
      key: RESULT_ROW.matched,
      label: t("credit-registration-likely-ignoring-batch-result-matched"),
      count: plan.matchedCount,
      emails: plan.matchedCount > 0 && (
        <>
          <StackedCell
            line={t("credit-registration-likely-ignoring-batch-emails-link", {
              count: plan.matchedCount,
            })}
            note={t("credit-registration-likely-ignoring-batch-emails-first-contact-and-earlier", {
              first: plan.matchedCount - plan.earlierEmailsCount,
              earlier: plan.earlierEmailsCount,
            })}
          />
          <div>
            {t("credit-registration-likely-ignoring-batch-emails-notice", {
              count: plan.noticeEmailCount,
            })}
          </div>
        </>
      ),
    },
    {
      key: RESULT_ROW.notEnrolled,
      label: t("credit-registration-likely-ignoring-batch-result-not-enrolled"),
      count: plan.notEnrolledCount,
      emails: plan.notEnrolledCount > 0 && (
        <span>
          {t("credit-registration-likely-ignoring-batch-emails-not-enrolled", {
            count: plan.notEnrolledCount,
          })}
        </span>
      ),
    },
    {
      key: RESULT_ROW.several,
      label: batchGroupLabel(t, SEVERAL_POSSIBLE),
      count: grouped.several_possible.length,
      emails: false as const,
    },
    {
      key: RESULT_ROW.handCheck,
      label: batchGroupLabel(t, HAND_CHECK),
      count: grouped.hand_check.length,
      emails: false as const,
    },
  ]
  const resultColumns: TableColumnDef<(typeof resultRows)[number]>[] = [
    {
      id: BATCH_COLUMN.result,
      header: t("credit-registration-likely-ignoring-batch-column-result"),
      cell: ({ row: { original: row } }) => row.label,
    },
    {
      id: BATCH_COLUMN.students,
      header: t("credit-registration-likely-ignoring-batch-column-students"),
      meta: { align: ALIGN_END },
      cell: ({ row: { original: row } }) => row.count,
    },
    {
      id: BATCH_COLUMN.emails,
      header: t("credit-registration-likely-ignoring-batch-column-emails"),
      meta: { grow: true },
      cell: ({ row: { original: row } }) =>
        row.emails || (
          <span className={noteCss}>
            {t("credit-registration-likely-ignoring-batch-emails-none")}
          </span>
        ),
    },
  ]

  const totals = result ? runTotals(result) : null

  const confirmStep = (
    <FormSection title={t("credit-registration-likely-ignoring-batch-confirm-heading")}>
      <div className={stackCss}>
        <DescriptionList
          items={[
            ...levelFacts,
            {
              label: t("credit-registration-likely-ignoring-batch-fact-total-emails"),
              value: plan.totalEmailCount,
            },
          ]}
        />
        <Table
          caption={t("credit-registration-likely-ignoring-batch-result-caption")}
          columns={resultColumns}
          rows={resultRows}
          rowKey={(row) => row.key}
          rowHover={false}
        />
        <Infobox tone={TONE.WARNING}>
          <p>
            {t("credit-registration-likely-ignoring-batch-confirm-warning-recheck", {
              count: plan.rows.length,
            })}
          </p>
          <p>{t("credit-registration-likely-ignoring-batch-confirm-warning-irreversible")}</p>
        </Infobox>
        <Checkbox<Fields>
          name="isUnderstood"
          control={control}
          label={t("credit-registration-likely-ignoring-batch-understand", {
            count: plan.totalEmailCount,
          })}
        />
        {mutation.isError && <ErrorNotice error={mutation.error} density={DENSITY_COMPACT} />}
      </div>
    </FormSection>
  )

  const doneStep = totals && (
    <Infobox
      tone={totals.failedCount > 0 ? TONE.WARNING : TONE.SUCCESS}
      heading={t("credit-registration-likely-ignoring-batch-done-heading")}
    >
      {[
        {
          count: totals.matchedCount,
          text: t("credit-registration-likely-ignoring-batch-done-matched", {
            count: totals.matchedCount,
          }),
        },
        {
          count: totals.notEnrolledCount,
          text: t("credit-registration-likely-ignoring-batch-done-not-enrolled", {
            count: totals.notEnrolledCount,
          }),
        },
        {
          count: totals.skippedCount,
          text: t("credit-registration-likely-ignoring-batch-done-skipped", {
            count: totals.skippedCount,
          }),
        },
        {
          count: totals.failedCount,
          text: t("credit-registration-likely-ignoring-batch-done-failed", {
            count: totals.failedCount,
          }),
        },
      ]
        .filter(({ count }) => count > 0)
        .map(({ text }) => (
          <p key={text}>{text}</p>
        ))}
    </Infobox>
  )

  const body = (() => {
    if (doneStep) {
      return doneStep
    }
    if (previewQuery.isPending) {
      return <p className={noteCss}>{t("credit-registration-likely-ignoring-batch-loading")}</p>
    }
    if (previewQuery.isError) {
      return <ErrorNotice error={previewQuery.error} density={DENSITY_COMPACT} />
    }
    if (preview && rows.length === 0) {
      return <p className={noteCss}>{t("credit-registration-likely-ignoring-batch-empty")}</p>
    }
    return step === STEP.choose ? chooseStep : step === STEP.preview ? previewStep : confirmStep
  })()

  const goTo = (next: Step) => () => setStep(next)
  const canRun = isUnderstood && plan.rows.length > 0
  const next = (to: Step): DialogAction => ({
    label: t("credit-registration-likely-ignoring-batch-next"),
    variant: BUTTON_PRIMARY,
    disabled: rows.length === 0,
    onPress: goTo(to),
  })
  const back = (to: Step): DialogAction => ({
    label: t("credit-registration-likely-ignoring-batch-back"),
    variant: BUTTON_SECONDARY,
    disabled: mutation.isPending,
    onPress: goTo(to),
  })
  const actions: readonly [DialogAction, ...DialogAction[]] = (() => {
    if (doneStep) {
      return [
        {
          label: t("credit-registration-likely-ignoring-batch-close"),
          variant: BUTTON_PRIMARY,
          onPress: close,
        },
      ]
    }
    switch (step) {
      case STEP.choose:
        return [next(STEP.preview)]
      case STEP.preview:
        return [back(STEP.choose), next(STEP.confirm)]
      case STEP.confirm:
        return [
          back(STEP.preview),
          {
            label: t("credit-registration-likely-ignoring-batch-run", { count: plan.rows.length }),
            variant: BUTTON_PRIMARY,
            isLoading: mutation.isPending,
            disabledReason: canRun
              ? undefined
              : t("credit-registration-likely-ignoring-batch-check-the-box"),
            disabledReasonDisplay: REASON_BESIDE,
            onPress: () => mutation.mutate(),
          },
        ]
    }
  })()

  return (
    <Dialog
      open={isOpen}
      onClose={close}
      size="wide"
      placement="top"
      title={t("credit-registration-likely-ignoring-batch-title")}
      description={
        rows.length > 0
          ? t("credit-registration-likely-ignoring-batch-summary", {
              count: rows.length,
              courses: t("credit-registration-likely-ignoring-batch-courses", {
                count: courseCount,
              }),
            })
          : undefined
      }
      footerStart={
        doneStep ? undefined : (
          <Button variant={BUTTON_SECONDARY} size="medium" onPress={close}>
            {t("credit-registration-likely-ignoring-batch-close")}
          </Button>
        )
      }
      actions={actions}
    >
      <div className={stackCss}>
        <Stepper
          aria-label={t("credit-registration-likely-ignoring-batch-steps")}
          currentStep={doneStep ? stepStates.length : step}
          steps={stepStates}
        />
        {body}
      </div>
    </Dialog>
  )
}

export default LikelyIgnoringBatchDialog
