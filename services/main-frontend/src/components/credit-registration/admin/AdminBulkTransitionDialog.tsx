"use client"

import { css } from "@emotion/css"
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react"
import type { Control } from "react-hook-form"
import { useForm, useWatch } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { adminBulkTransitionCreditRegistrations } from "@/generated/api/sdk.generated"
import type {
  AdminBulkTransitionResult,
  AdminCreditRegistrationRow,
  CreditRegistrationAdminAction,
} from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import type { DialogAction } from "@/shared-module/components"
import {
  Checkbox,
  Dialog,
  Disclosure,
  Infobox,
  Link,
  Meter,
  normalizeErrorForDisplay,
  Select,
} from "@/shared-module/components"

import {
  BUTTON_DANGER,
  BUTTON_PRIMARY,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  PLAIN_DISCLOSURE,
  TONE,
} from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import { refusalSentence } from "../resubmissionRefusal"
import { dialogFormCss, noteCss, proseCss } from "../styles"
import { AUDIT_ACTION } from "./auditActions"
import type { BulkRunTotals } from "./bulkRun"
import { actedOnIds, runInBatches } from "./bulkRun"
import type { BulkActionChoice } from "./bulkTransitionActions"
import {
  BULK_ACTIONS,
  bulkAction,
  CANCEL_HANDLED_ANOTHER_WAY,
  countResubmissionRisk,
  groupSelectionByState,
  includesUncertain,
  isVerdictChoice,
  MARK_NOT_ENROLLED,
  MARK_WRONG_COURSE,
  requiresReason,
  selectionSummary,
  WITHDRAW_VERDICT,
} from "./bulkTransitionActions"
import { ReasonField } from "./ReasonConfirmDialog"
import { CANCELLED, CHECK_NOW, CLEAR_ATTENTION, READY_TO_SUBMIT } from "./TransitionTargetSelect"
import { useBulkRun } from "./useBulkRun"
import { VerdictMessageFields, WrongCourseField } from "./VerdictMessageFields"

const LIKELY_REJECTED_AGAIN = "likely_rejected_again" as const
const REPLACES_REVERSED_ATTAINMENT = "replaces_reversed_attainment" as const
const PROGRESS = "progress" as const

/** No action is chosen for the operator: over a mixed selection every default is wrong for some row. */
const NO_ACTION = "" as const

interface Fields {
  action: BulkActionChoice | typeof NO_ACTION
  reason: string
  message: string
  emailStudent: boolean
  wrongCourse: string
  cancelUnderstood: boolean
  repeatUnderstood: boolean
  includeUncertain: boolean
}

const DEFAULT_FIELDS: Fields = {
  action: NO_ACTION,
  reason: "",
  message: "",
  emailStudent: true,
  wrongCourse: "",
  cancelUnderstood: false,
  repeatUnderstood: false,
  includeUncertain: false,
}

const ACTION_LABEL_KEYS = {
  [READY_TO_SUBMIT]: "credit-registration-admin-target-resubmit",
  [CHECK_NOW]: "credit-registration-admin-target-check-now",
  [CLEAR_ATTENTION]: "credit-registration-admin-target-clear-attention",
  [CANCELLED]: "credit-registration-admin-target-cancel",
  [MARK_NOT_ENROLLED]: "credit-registration-admin-target-mark-not-enrolled",
  [MARK_WRONG_COURSE]: "credit-registration-admin-target-mark-wrong-course",
  [WITHDRAW_VERDICT]: "credit-registration-admin-target-withdraw-verdict",
  [CANCEL_HANDLED_ANOTHER_WAY]: "credit-registration-admin-target-handled-another-way",
} as const satisfies Record<BulkActionChoice, string>

const ACTION_DESCRIPTION_KEYS = {
  [READY_TO_SUBMIT]: "credit-registration-admin-resubmit-description",
  [CHECK_NOW]: "credit-registration-admin-check-now-bulk-description",
  [CLEAR_ATTENTION]: "credit-registration-admin-clear-attention-description",
  [CANCELLED]: "credit-registration-admin-cancel-description",
  [MARK_NOT_ENROLLED]: "credit-registration-admin-mark-not-enrolled-bulk-description",
  [MARK_WRONG_COURSE]: "credit-registration-admin-mark-wrong-course-bulk-description",
  [WITHDRAW_VERDICT]: "credit-registration-admin-withdraw-verdict-bulk-description",
  [CANCEL_HANDLED_ANOTHER_WAY]: "credit-registration-admin-handled-another-way-bulk-description",
} as const satisfies Record<BulkActionChoice, string>

/** What the prefilled reason opens with, per action that needs a reason. */
const REASON_LEAD_KEYS = {
  [READY_TO_SUBMIT]: "credit-registration-admin-bulk-reason-lead-resubmit",
  [CHECK_NOW]: "credit-registration-admin-bulk-reason-lead-check-now",
  [CLEAR_ATTENTION]: "credit-registration-admin-bulk-reason-lead-clear-attention",
  [CANCELLED]: "credit-registration-admin-bulk-reason-lead-cancel",
  [CANCEL_HANDLED_ANOTHER_WAY]: "credit-registration-admin-bulk-reason-lead-handled-another-way",
} as const

/** The audit action a bulk action is logged under, which picks the earlier reasons offered. */
const auditActionOf = (choice: BulkActionChoice): CreditRegistrationAdminAction =>
  choice === CANCEL_HANDLED_ANOTHER_WAY ? CANCEL_HANDLED_ANOTHER_WAY : AUDIT_ACTION.TRANSITION_ITEM

const actionLabel = (t: CreditRegistrationTFunction, choice: BulkActionChoice): string =>
  t(ACTION_LABEL_KEYS[choice])

/** The reason a link from Needs attention prefills for `choice`; empty where none is needed. */
export const prefilledReason = (
  t: CreditRegistrationTFunction,
  choice: BulkActionChoice | typeof NO_ACTION,
  section: string | null,
): string => {
  if (section === null || choice === NO_ACTION || !requiresReason(choice)) {
    return ""
  }
  const lead = t(REASON_LEAD_KEYS[choice as keyof typeof REASON_LEAD_KEYS])
  return t("credit-registration-admin-bulk-reason", { lead, section })
}

const studentListCss = css`
  margin: 0;
  padding-left: var(--space-5);
  max-height: 16rem;
  overflow-y: auto;
`

const groupsCss = css`
  display: grid;
  gap: var(--space-2);
`

/** The students behind a group of ids, each linked to their registration. */
const StudentList: React.FC<{
  ids: readonly string[]
  rowsById: ReadonlyMap<string, AdminCreditRegistrationRow>
}> = ({ ids, rowsById }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return (
    <ul className={studentListCss}>
      {ids.map((id) => {
        const row = rowsById.get(id)
        return (
          <li key={id}>
            <Link href={creditRegistrationItemRoute(id)} prefetch={false}>
              {row ? formatUserName(row) || t("missing-name") : id}
            </Link>
            {row ? <span className={noteCss}> {row.course_name}</span> : null}
          </li>
        )
      })}
    </ul>
  )
}

/** What the server judged a run would do, or what it did; each group opens to its students. */
export const BulkOutcome: React.FC<{
  totals: BulkRunTotals
  choice: BulkActionChoice
  rowsById: ReadonlyMap<string, AdminCreditRegistrationRow>
  isPreview: boolean
}> = ({ totals, choice, rowsById, isPreview }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const action = actionLabel(t, choice)
  const count = totals.appliedIds.length
  return (
    <div className={groupsCss}>
      {count > 0 && (
        <Disclosure
          variant={PLAIN_DISCLOSURE}
          title={
            isPreview
              ? t("credit-registration-admin-bulk-preview-applies", { count, action })
              : t("credit-registration-admin-bulk-done", { count, action })
          }
        >
          <StudentList ids={totals.appliedIds} rowsById={rowsById} />
        </Disclosure>
      )}
      {totals.cancelledWithdrawnIds.length > 0 && (
        <Disclosure
          variant={PLAIN_DISCLOSURE}
          title={t(
            isPreview
              ? "credit-registration-admin-bulk-preview-cancels-withdrawn"
              : "credit-registration-admin-bulk-cancelled-withdrawn",
            { count: totals.cancelledWithdrawnIds.length },
          )}
        >
          <StudentList ids={totals.cancelledWithdrawnIds} rowsById={rowsById} />
        </Disclosure>
      )}
      {totals.skipped.map((skip) => (
        <Disclosure
          key={skip.refusal}
          variant={PLAIN_DISCLOSURE}
          title={t("credit-registration-admin-bulk-skipped", {
            count: skip.count,
            reason: refusalSentence(t, skip.refusal),
          })}
        >
          <StudentList ids={skip.credit_registration_ids} rowsById={rowsById} />
        </Disclosure>
      ))}
      {totals.notFoundCount > 0 && (
        <p className={noteCss}>
          {t("credit-registration-admin-bulk-not-found", { count: totals.notFoundCount })}
        </p>
      )}
    </div>
  )
}

/** The fields the chosen action needs, and what it means for this selection. */
const ActionFields: React.FC<{
  control: Control<Fields>
  rows: readonly AdminCreditRegistrationRow[]
}> = ({ control, rows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const action = useWatch({ control, name: "action" })
  const includeUncertain = useWatch({ control, name: "includeUncertain" })
  if (action === NO_ACTION) {
    return null
  }
  const uncertainCount = rows.filter((row) => row.state === "submission_uncertain").length
  const reversedCount = countResubmissionRisk(REPLACES_REVERSED_ATTAINMENT, rows)
  return (
    <>
      <p className={proseCss}>{t(ACTION_DESCRIPTION_KEYS[action])}</p>
      {(action === READY_TO_SUBMIT || action === CANCELLED) &&
        uncertainCount > 0 &&
        !includesUncertain(action, includeUncertain) && (
          <p className={noteCss}>
            {t("credit-registration-admin-bulk-uncertain-note", { count: uncertainCount })}
          </p>
        )}
      {action === READY_TO_SUBMIT && uncertainCount > 0 && (
        <Checkbox
          name="includeUncertain"
          control={control}
          label={t("credit-registration-admin-bulk-include-uncertain", { count: uncertainCount })}
        />
      )}
      {includesUncertain(action, includeUncertain) && uncertainCount > 0 && (
        <Infobox tone={TONE.WARNING}>
          {t("credit-registration-admin-include-uncertain-warning")}
        </Infobox>
      )}
      {action === READY_TO_SUBMIT && reversedCount > 0 && (
        <Infobox tone={TONE.INFO}>
          {t("credit-registration-admin-bulk-reversed-count", { count: reversedCount })}
        </Infobox>
      )}
      {action === MARK_WRONG_COURSE && (
        <WrongCourseField control={control} studentCount={rows.length} />
      )}
      {isVerdictChoice(action) && (
        <VerdictMessageFields control={control} studentCount={rows.length} />
      )}
      {requiresReason(action) && (
        <ReasonField control={control} auditAction={auditActionOf(action)} />
      )}
    </>
  )
}

/** The confirmations a run needs once the preview has said which rows it changes. */
const PreviewConfirmations: React.FC<{
  control: Control<Fields>
  choice: BulkActionChoice
  appliedRows: readonly AdminCreditRegistrationRow[]
}> = ({ control, choice, appliedRows }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const repeatCount = countResubmissionRisk(LIKELY_REJECTED_AGAIN, appliedRows)
  const isCancel = choice === CANCELLED || choice === CANCEL_HANDLED_ANOTHER_WAY
  return (
    <>
      {choice === READY_TO_SUBMIT && repeatCount > 0 && (
        <>
          <Infobox tone={TONE.WARNING}>
            {t("credit-registration-admin-bulk-repeat-count", { count: repeatCount })}
          </Infobox>
          <Checkbox
            name="repeatUnderstood"
            control={control}
            rules={{ required: t("required-field") }}
            label={t("credit-registration-admin-resubmit-repeat-confirm")}
          />
        </>
      )}
      {isCancel && appliedRows.length > 0 && (
        <>
          <Infobox tone={TONE.DANGER}>{t("credit-registration-admin-bulk-cancel-warning")}</Infobox>
          <Checkbox
            name="cancelUnderstood"
            control={control}
            rules={{ required: t("required-field") }}
            label={t("credit-registration-admin-bulk-cancel-confirm", {
              count: appliedRows.length,
            })}
          />
        </>
      )}
    </>
  )
}

interface Props {
  open: boolean
  onClose: () => void
  /** The rows to act on, as they were when the dialog opened. */
  rows: readonly AdminCreditRegistrationRow[]
  /**
   * The Needs attention section the picker was opened on, in words, which the prefilled reason
   * names; `null` leaves the reason empty.
   */
  reasonSection: string | null
  /** After a run that changed rows, finished or stopped: the caller clears its selection and refreshes. */
  onRunEnded: () => void
}

/**
 * Applies one action to every selected row: choose it, preview what the server would do, then
 * send in batches the endpoint takes, with progress, continuing after a failed batch.
 *
 * Which rows an action applies to is the server's per-row rule, so the preview is a dry run of
 * the same call, and the run sends only the rows the preview found applicable.
 */
const AdminBulkTransitionDialog: React.FC<Props> = ({
  open,
  onClose,
  rows,
  reasonSection,
  onRunEnded,
}) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const { t: tErrors } = useTranslation("errors")
  const errorText = (error: unknown) => normalizeErrorForDisplay(error, tErrors).title
  const { control, handleSubmit, setValue, getValues, reset, watch } = useForm<Fields>({
    defaultValues: DEFAULT_FIELDS,
  })
  const [preview, setPreview] = useState<BulkRunTotals | null>(null)
  const [previewError, setPreviewError] = useState<unknown>(null)
  const [isPreviewing, setIsPreviewing] = useState(false)
  const rowsById = useMemo(() => new Map(rows.map((row) => [row.id, row])), [rows])
  const format = (value: number) => value.toLocaleString(i18n.language)

  const action = watch("action")
  const lastPrefill = useRef("")
  useEffect(() => {
    const next = prefilledReason(t, action, reasonSection)
    const current = getValues("reason")
    // An edited reason is the admin's own and stays; one still as prefilled follows the action.
    if (current === "" || current === lastPrefill.current) {
      setValue("reason", next)
    }
    lastPrefill.current = next
  }, [action, reasonSection, t, getValues, setValue])

  const sendBatch = useCallback(
    (fields: Fields, batchIds: string[], isDryRun: boolean): Promise<AdminBulkTransitionResult> => {
      // Only reachable after the form validated, so an action is chosen.
      const choice = fields.action as BulkActionChoice
      return adminBulkTransitionCreditRegistrations({
        body: {
          action: bulkAction(choice, fields),
          credit_registration_ids: batchIds,
          dry_run: isDryRun,
          include_uncertain: includesUncertain(choice, fields.includeUncertain),
          ...includeIf(requiresReason(choice), { reason: fields.reason }),
        },
      })
    },
    [],
  )
  const bulkRun = useBulkRun(
    useCallback(
      (batchIds: string[]) => sendBatch(getValues(), batchIds, false),
      [sendBatch, getValues],
    ),
  )
  const runState = bulkRun.state

  const runPreview = handleSubmit(async (fields) => {
    setIsPreviewing(true)
    setPreviewError(null)
    const outcome = await runInBatches({
      ids: rows.map((row) => row.id),
      send: (batchIds) => sendBatch(fields, batchIds, true),
    })
    setIsPreviewing(false)
    if (outcome.kind === "failed") {
      setPreviewError(outcome.error)
      return
    }
    setPreview(outcome.totals)
  })

  const appliedRows = useMemo(
    () => (preview?.appliedIds ?? []).flatMap((id) => rowsById.get(id) ?? []),
    [preview, rowsById],
  )

  const startRun = handleSubmit(async () => {
    if (!preview) {
      return
    }
    const outcome = await bulkRun.start(actedOnIds(preview))
    if (actedOnIds(outcome.totals).length > 0) {
      onRunEnded()
    }
  })

  const continueRun = async () => {
    const outcome = await bulkRun.continueRun()
    if (outcome) {
      onRunEnded()
    }
  }

  const close = () => {
    if (runState.kind === "running") {
      return
    }
    setPreview(null)
    setPreviewError(null)
    bulkRun.reset()
    reset(DEFAULT_FIELDS)
    lastPrefill.current = ""
    onClose()
  }

  const backToForm = () => {
    setPreview(null)
    setValue("cancelUnderstood", false)
    setValue("repeatUnderstood", false)
  }

  const choice = action === NO_ACTION ? null : action
  const closeAction: DialogAction = {
    label: t("button-text-close"),
    variant: BUTTON_SECONDARY,
    onPress: close,
  }

  const stage = ((): {
    body: React.ReactNode
    actions: readonly [DialogAction, ...DialogAction[]] | null
  } => {
    if (runState.kind === "running") {
      return {
        body: (
          <>
            <Meter
              kind={PROGRESS}
              value={runState.sentCount}
              maxValue={runState.totalCount}
              label={t("credit-registration-admin-bulk-progress-label")}
              valueLabel={t("credit-registration-admin-bulk-progress", {
                sent: format(runState.sentCount),
                total: format(runState.totalCount),
              })}
            />
            <p className={noteCss}>{t("credit-registration-admin-bulk-keep-page-open")}</p>
          </>
        ),
        actions: null,
      }
    }
    if (runState.kind === "stopped" && choice) {
      return {
        body: (
          <>
            <Infobox tone={TONE.DANGER} announce>
              {t("credit-registration-admin-bulk-stopped", {
                sent: format(runState.sentCount),
                total: format(runState.totalCount),
                error: errorText(runState.error),
              })}
            </Infobox>
            <BulkOutcome
              totals={runState.totals}
              choice={choice}
              rowsById={rowsById}
              isPreview={false}
            />
          </>
        ),
        actions: [
          closeAction,
          {
            label: t("credit-registration-admin-bulk-continue"),
            variant: BUTTON_PRIMARY,
            onPress: () => void continueRun(),
          },
        ],
      }
    }
    if (runState.kind === "finished" && choice) {
      return {
        body: (
          <BulkOutcome
            totals={runState.totals}
            choice={choice}
            rowsById={rowsById}
            isPreview={false}
          />
        ),
        actions: [closeAction],
      }
    }
    if (preview && choice) {
      const isCancel = choice === CANCELLED || choice === CANCEL_HANDLED_ANOTHER_WAY
      const actedOnCount = actedOnIds(preview).length
      return {
        body: (
          <>
            <BulkOutcome totals={preview} choice={choice} rowsById={rowsById} isPreview />
            {actedOnCount === 0 && (
              <p className={proseCss}>{t("credit-registration-admin-bulk-nothing-applies")}</p>
            )}
            <PreviewConfirmations control={control} choice={choice} appliedRows={appliedRows} />
          </>
        ),
        actions: [
          { label: t("back"), variant: BUTTON_SECONDARY, onPress: backToForm },
          {
            label: t("credit-registration-admin-bulk-run", {
              count: actedOnCount,
              formattedCount: format(actedOnCount),
            }),
            variant: isCancel ? BUTTON_DANGER : BUTTON_PRIMARY,
            disabled: actedOnCount === 0,
            onPress: () => void startRun(),
          },
        ],
      }
    }
    return {
      body: (
        <>
          <Select
            name="action"
            control={control}
            label={t("label-credit-registration-transition-target")}
            placeholder={t("credit-registration-admin-bulk-choose-action")}
            rules={{ required: t("required-field") }}
            options={BULK_ACTIONS.map((one) => ({ value: one, label: actionLabel(t, one) }))}
          />
          <p className={noteCss}>{selectionSummary(t, groupSelectionByState(rows)).join(", ")}</p>
          <ActionFields control={control} rows={rows} />
          {previewError !== null && (
            <Infobox tone={TONE.DANGER} announce>
              {t("credit-registration-admin-bulk-preview-failed", {
                error: errorText(previewError),
              })}
            </Infobox>
          )}
        </>
      ),
      actions: [
        closeAction,
        {
          label: t("credit-registration-admin-bulk-preview"),
          variant: BUTTON_PRIMARY,
          isLoading: isPreviewing,
          onPress: () => void runPreview(),
        },
      ],
    }
  })()

  const isRunning = runState.kind === "running"
  const title = t("credit-registration-admin-bulk-transition-title", { count: rows.length })
  const form = (
    <form className={dialogFormCss} onSubmit={(event) => event.preventDefault()}>
      {stage.body}
    </form>
  )
  return stage.actions ? (
    <Dialog open={open} onClose={close} title={title} actions={stage.actions} placement="top">
      {form}
    </Dialog>
  ) : (
    <Dialog
      open={open}
      onClose={close}
      title={title}
      placement="top"
      isDismissable={!isRunning}
      isKeyboardDismissDisabled={isRunning}
      showCloseButton={!isRunning}
    >
      {form}
    </Dialog>
  )
}

export default AdminBulkTransitionDialog
