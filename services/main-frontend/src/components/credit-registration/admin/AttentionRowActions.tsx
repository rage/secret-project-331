"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { adminAddCreditRegistrationNote } from "@/generated/api/sdk.generated"
import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { showSuccessNotification } from "@/shared-module/common/components/Notifications/notificationHelpers"
import type { MenuItemDescriptor } from "@/shared-module/components"
import { Button, Link, Menu } from "@/shared-module/components"

import { BUTTON_SECONDARY, BUTTON_TERTIARY, CREDIT_REGISTRATION_NS } from "../constants"
import { failureActionLabel } from "../registrationFailures"
import { noteCss, stackedCellCss } from "../styles"
import { useIsAccountLinkingEnabled } from "../useIsAccountLinkingEnabled"
import type { DialogOpenState } from "./AdminActionDialog"
import { useInvalidateAttentionItems } from "./adminCreditRegistrationHooks"
import AdminDismissAttentionButton from "./AdminDismissAttentionButton"
import AdminLinkingCandidatesDialog from "./AdminLinkingCandidatesDialog"
import { unitConfigurationHref } from "./adminLinks"
import AdminManualLinkDialog from "./AdminManualLinkDialog"
import AdminResendLinkingEmailDialog from "./AdminResendLinkingEmailDialog"
import type { ActionResult } from "./AdminTransitionBlock"
import { CancelExplanation, CHECK_NOW_COPY, TransitionAction } from "./AdminTransitionBlock"
import { useAttentionRowResult } from "./attentionRowResults"
import { AUDIT_ACTION } from "./auditActions"
import EnrollmentVerdictDialog from "./EnrollmentVerdictDialog"
import { VERDICT_KIND } from "./enrollmentVerdicts"
import { useFetchEnrolmentListNow } from "./FetchEnrolmentListNowButton"
import type { HandActionOffer, RemedyOffer } from "./handActionOffers"
import { CHECK_NOW_OFFER, handActionOffers, renderableRemedies, RESUBMIT } from "./handActionOffers"
import LookIntoDialog from "./LookIntoDialog"
import { lookIntoPlacement } from "./lookIntoPlacement"
import {
  GUESS_FROM_ENROLMENT_LIST,
  useStudentNumberStuckActions,
} from "./studentNumberStuckActions"
import { CANCELLED, CHECK_NOW, CLEAR_ATTENTION, READY_TO_SUBMIT } from "./TransitionTargetSelect"
import { useReasonConfirmAction } from "./useReasonConfirmAction"

const EMAIL_STUDENT: RemedyOffer = "email_student"
const FETCH_NOW = "fetch_enrolment_list_now"
const CANCEL = "cancel"
const CLEAR_ATTENTION_KEY = "clear_attention"
const SISU_DATA = "sisu_data"
const LOOK_INTO = "look_into"
const MARK_NOT_ENROLLED = "mark_not_enrolled"
const MARK_WRONG_COURSE = "mark_wrong_course"
const DESTRUCTIVE = "destructive" as const

/** Running late rows only get the actions that push them along. */
const RUNNING_LATE_OFFERS: ReadonlySet<HandActionOffer> = new Set([RESUBMIT, CHECK_NOW_OFFER])

const actionsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2) var(--space-3);
  align-items: center;
`

/** One thing the row lets a person do: a link to go to, something to run, or a dialog to open. */
type RowAction = {
  key: string
  label: string
  isDestructive?: boolean
} & (
  | { href: string }
  | { onRun: () => void; isPending?: boolean }
  | { dialog: (openState: DialogOpenState) => React.ReactNode }
)

/**
 * A Needs attention row's actions: its best remedy as a button, the others and Add a note in a
 * More menu, and Dismiss last. The lead button depends only on the row's reasons; a row stuck on a
 * student number leads with "Look into this" and keeps the linking actions in More. Cancel appears
 * once Sisu has stopped accepting retries, or on a registration's own page wherever the server
 * allows it. A pressed row keeps the verdicts in More, and "Look into this" there too where it can
 * help; see `lookIntoPlacement`.
 */
const AttentionRowActions: React.FC<{
  item: CreditRegistrationAttentionItem
  /** Leave out where the Sisu data is already on the page. */
  onOpenSisuData?: () => void
  /** On a page about one registration: offers clearing the pipeline's own flag, and Cancel
   * wherever the server allows it. */
  isRegistrationPage?: boolean
}> = ({ item, onOpenSisuData, isRegistrationPage = false }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const isAccountLinkingEnabled = useIsAccountLinkingEnabled()
  const stuckActions = useStudentNumberStuckActions()
  const [lastResult, setLastResult] = useAttentionRowResult(item.credit_registration_id)
  // A verdict or a look-into outcome takes the row off the list, and the message beside it with it.
  const reportLeavingResult = (result: ActionResult) => {
    if (result.isApplied) {
      showSuccessNotification({ message: result.message })
    } else {
      setLastResult(result)
    }
  }
  // On a registration's page, any applied move can end its attention item and unmount this.
  const reportTransitionResult = isRegistrationPage ? reportLeavingResult : setLastResult
  const [openDialog, setOpenDialog] = useState<string | null>(null)
  const fetchNow = useFetchEnrolmentListNow(item.uh_course_code ?? "")
  const invalidateAttentionItems = useInvalidateAttentionItems({
    registrationId: item.credit_registration_id,
  })
  const addNote = useReasonConfirmAction({
    auditAction: AUDIT_ACTION.ADD_NOTE,
    mutationFn: ({ reason }) =>
      adminAddCreditRegistrationNote({
        path: { credit_registration_id: item.credit_registration_id },
        body: { note: reason },
      }),
    invalidate: () => void invalidateAttentionItems(),
    buttonLabel: t("credit-registration-admin-add-note"),
    dialogTitle: t("credit-registration-admin-add-note"),
    dialogMessage: t("credit-registration-admin-add-note-description"),
  })
  const isRunningLate = item.standing === "running_late"
  const canDismiss = item.standing === "needs_attention" || item.standing === "explained_by_problem"
  const isStudentNumberStuck = item.reasons.includes("student_number_stuck")
  const hasPress = Boolean(item.pressed_at)
  const lookInto = lookIntoPlacement(item)
  const studentName = formatUserName(item)
  const dialogOpenState = (key: string): DialogOpenState => ({
    isOpen: openDialog === key,
    onClose: () => setOpenDialog(null),
  })
  const emailAction: RowAction | null = item.email
    ? {
        key: EMAIL_STUDENT,
        label: failureActionLabel(t, EMAIL_STUDENT),
        href: `mailto:${item.email}`,
      }
    : null

  const { offers, recommended } = handActionOffers(
    item,
    renderableRemedies({
      hasEmail: Boolean(item.email),
      hasStudentNumber: Boolean(item.student_number),
      isAccountLinkingEnabled,
    }),
  )
  const resubmission =
    item.hand_actions.resubmission.kind === "allowed" ? item.hand_actions.resubmission : null
  const checkNowCopy = item.hand_actions.check_now
    ? CHECK_NOW_COPY[item.hand_actions.check_now]
    : null
  const isCancelAllowed = (item.hand_actions.cancel_refusal ?? null) === null
  const canCancel = isRegistrationPage
    ? isCancelAllowed
    : !isStudentNumberStuck &&
      !isRunningLate &&
      item.reasons.includes("retry_window_expired") &&
      isCancelAllowed

  const cancelAction: RowAction | null = canCancel
    ? {
        key: CANCEL,
        label: t("credit-registration-admin-target-cancel"),
        isDestructive: true,
        dialog: (openState: DialogOpenState) => (
          <TransitionAction
            registrationId={item.credit_registration_id}
            choice={CANCELLED}
            label={t("credit-registration-admin-target-cancel")}
            explanation={<CancelExplanation isSent={Boolean(item.submitted_at)} />}
            appliedMessage={t("credit-registration-admin-cancel-applied")}
            triggerVariant={BUTTON_SECONDARY}
            isDestructive
            onResult={reportTransitionResult}
            openState={openState}
          />
        ),
      }
    : null

  const offerAction = (offer: HandActionOffer): RowAction | null => {
    switch (offer) {
      case RESUBMIT:
        return resubmission
          ? {
              key: offer,
              label: t("credit-registration-admin-target-resubmit"),
              dialog: (openState) => (
                <TransitionAction
                  registrationId={item.credit_registration_id}
                  choice={READY_TO_SUBMIT}
                  label={t("credit-registration-admin-target-resubmit")}
                  explanation={t("credit-registration-admin-resubmit-description")}
                  appliedMessage={t("credit-registration-admin-resubmit-applied")}
                  triggerVariant={BUTTON_SECONDARY}
                  risk={resubmission.risk}
                  onResult={reportTransitionResult}
                  openState={openState}
                />
              ),
            }
          : null
      case CHECK_NOW_OFFER:
        return checkNowCopy
          ? {
              key: offer,
              label: t(checkNowCopy.label),
              dialog: (openState) => (
                <TransitionAction
                  registrationId={item.credit_registration_id}
                  choice={CHECK_NOW}
                  label={t(checkNowCopy.label)}
                  explanation={t(checkNowCopy.description)}
                  appliedMessage={t("credit-registration-admin-check-now-applied")}
                  triggerVariant={BUTTON_SECONDARY}
                  onResult={reportTransitionResult}
                  openState={openState}
                />
              ),
            }
          : null
      case "fix_module_configuration":
        return {
          key: offer,
          label: failureActionLabel(t, offer),
          href: unitConfigurationHref(item.course_id),
        }
      case "email_student":
        return emailAction
      case "link_student_number_by_hand": {
        const studentNumber = item.student_number
        return studentNumber
          ? {
              key: offer,
              label: failureActionLabel(t, offer),
              dialog: (openState) =>
                openState.isOpen && (
                  <AdminManualLinkDialog
                    {...openState}
                    account={{
                      userId: item.user_id,
                      name: studentName,
                      email: item.email ?? null,
                    }}
                    studentNumber={studentNumber}
                  />
                ),
            }
          : null
      }
      case "resend_student_number_link": {
        const studentNumber = item.student_number
        return studentNumber
          ? {
              key: offer,
              label: failureActionLabel(t, offer),
              dialog: (openState) => (
                <AdminResendLinkingEmailDialog
                  {...openState}
                  studentNumber={studentNumber}
                  courseOrTargetId={item.course_or_target_id}
                  courseName={item.course_name}
                />
              ),
            }
          : null
      }
    }
  }

  const actions: RowAction[] = (
    isStudentNumberStuck
      ? [
          ...stuckActions
            // "Look into this" starts from the same guess, with more around it.
            .filter((action) => action.key !== GUESS_FROM_ENROLMENT_LIST)
            .map((action): RowAction => ({
              ...action,
              dialog: (openState) =>
                action.key === GUESS_FROM_ENROLMENT_LIST ? (
                  <AdminLinkingCandidatesDialog
                    {...openState}
                    registrationId={item.credit_registration_id}
                  />
                ) : (
                  openState.isOpen && (
                    <AdminManualLinkDialog
                      {...openState}
                      account={{
                        userId: item.user_id,
                        name: studentName,
                        email: item.email ?? null,
                      }}
                    />
                  )
                ),
            })),
          emailAction,
          item.uh_course_code
            ? {
                key: FETCH_NOW,
                label: t("credit-registration-look-into-fetch-enrollment-list-now"),
                onRun: () => void fetchNow.run(),
                isPending: fetchNow.isPending,
              }
            : null,
          cancelAction,
        ]
      : [
          // The recommended remedy leads; the order of the rest is the offers' own.
          ...offers
            .filter((offer) => !isRunningLate || RUNNING_LATE_OFFERS.has(offer))
            .toSorted((a, b) => Number(b === recommended) - Number(a === recommended))
            .map((offer) => offerAction(offer)),
          cancelAction,
        ]
  ).filter((action): action is RowAction => action !== null)

  const verdictAction = (
    key: typeof MARK_NOT_ENROLLED | typeof MARK_WRONG_COURSE,
    label: string,
  ): RowAction => ({
    key,
    label,
    dialog: (openState) =>
      openState.isOpen && (
        <EnrollmentVerdictDialog
          {...openState}
          kind={key === MARK_NOT_ENROLLED ? VERDICT_KIND.notEnrolled : VERDICT_KIND.wrongCourse}
          registrationId={item.credit_registration_id}
          courseCode={item.uh_course_code}
          onResult={reportLeavingResult}
        />
      ),
  })
  // The verdicts follow Email the student, the other way of telling the student what is missing.
  const withVerdictActions = (others: RowAction[]): RowAction[] => {
    if (!hasPress) {
      return others
    }
    const verdicts = [
      verdictAction(MARK_NOT_ENROLLED, t("credit-registration-look-into-not-enrolled-in-sisu")),
      verdictAction(MARK_WRONG_COURSE, t("credit-registration-look-into-enrolled-on-wrong-course")),
    ]
    const at = others.findIndex((action) => action.key === EMAIL_STUDENT) + 1
    return at === 0 ? [...others, ...verdicts] : others.toSpliced(at, 0, ...verdicts)
  }
  const lookIntoAction: RowAction = {
    key: LOOK_INTO,
    label: t("credit-registration-look-into-this"),
    dialog: (openState) =>
      openState.isOpen && (
        <LookIntoDialog
          item={item}
          isOpen={openState.isOpen}
          onClose={openState.onClose}
          onDone={(message) => reportLeavingResult({ isApplied: true, message })}
        />
      ),
  }
  const clearAttention: RowAction | null =
    isRegistrationPage && item.needs_admin_attention
      ? {
          key: CLEAR_ATTENTION_KEY,
          label: t("credit-registration-admin-target-clear-attention"),
          dialog: (openState) => (
            <TransitionAction
              registrationId={item.credit_registration_id}
              choice={CLEAR_ATTENTION}
              label={t("credit-registration-admin-target-clear-attention")}
              explanation={t("credit-registration-admin-clear-attention-description")}
              appliedMessage={t("credit-registration-admin-attention-cleared")}
              triggerVariant={BUTTON_TERTIARY}
              onResult={reportTransitionResult}
              openState={openState}
            />
          ),
        }
      : null
  const main = lookInto === "lead" ? lookIntoAction : actions[0]
  const rest = [
    ...(lookInto === "menu" ? [lookIntoAction] : []),
    ...withVerdictActions(actions).filter((action) => action !== main),
    ...(clearAttention ? [clearAttention] : []),
  ]
  const rowActions = main ? [main, ...rest] : rest

  const run = (action: RowAction) =>
    "onRun" in action ? action.onRun : () => setOpenDialog(action.key)
  const menuItems = [
    ...rest.map((action): MenuItemDescriptor => ({
      key: action.key,
      label: action.label,
      ...("href" in action ? { href: action.href } : { onAction: run(action) }),
      ...("isPending" in action && action.isPending ? { isDisabled: true } : {}),
      ...(action.isDestructive ? { tone: DESTRUCTIVE } : {}),
    })),
    // Never the row's button: these are beside the remedies, not one of them.
    ...(item.uh_course_code && onOpenSisuData
      ? [
          {
            key: SISU_DATA,
            label: t("credit-registration-sisu-data"),
            onAction: onOpenSisuData,
          },
        ]
      : []),
    addNote.item,
  ]

  return (
    <span className={stackedCellCss}>
      <span className={actionsCss}>
        {main &&
          ("href" in main ? (
            <Link href={main.href} styledAsButton variant={BUTTON_SECONDARY} size="medium">
              {main.label}
            </Link>
          ) : (
            <Button
              variant={BUTTON_SECONDARY}
              size="medium"
              isLoading={"isPending" in main && main.isPending}
              onClick={run(main)}
            >
              {main.label}
            </Button>
          ))}
        <Menu
          label={t("credit-registration-admin-more-actions")}
          size="medium"
          aria-label={t("credit-registration-admin-more-actions-for", { student: studentName })}
          items={menuItems}
        />
        {canDismiss && <AdminDismissAttentionButton registrationId={item.credit_registration_id} />}
      </span>
      {lastResult && <span className={noteCss}>{lastResult.message}</span>}
      {addNote.dialog}
      {rowActions.map(
        (action) =>
          "dialog" in action && (
            <React.Fragment key={action.key}>
              {action.dialog(dialogOpenState(action.key))}
            </React.Fragment>
          ),
      )}
    </span>
  )
}

export default AttentionRowActions
