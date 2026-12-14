"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { RegistrationStatusBadge } from "@/components/credit-registration/registrationStatus/RegistrationStatusBadge"
import { RegistrationStatusHeadline } from "@/components/credit-registration/registrationStatus/RegistrationStatusHeadline"
import {
  type RegistrationStatusState,
  registrationStatusTone,
} from "@/components/credit-registration/registrationStatus/registrationStatusState"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { Button, Infobox, Link, Row, Stack, subheadingCss } from "@/shared-module/components"

import { BUTTON_PRIMARY, BUTTON_SECONDARY, CREDIT_REGISTRATION_NS } from "./constants"

export interface RegistrationCardAction {
  key: string
  label: string
  /** Where it goes. Pass exactly one of `href` and `onAct`. */
  href?: string
  onAct?: () => void
  isLoading?: boolean
}

export interface RegistrationStatusCardProps {
  state: RegistrationStatusState
  /** The status in the reader's words. */
  headline: string
  /** What the status means and what happens next. */
  explanation: React.ReactNode
  /**
   * The course, the module, the student. Passing it switches the card to list context: the subject
   * becomes the heading and the state a badge beside it, rather than the subject captioning a big
   * coloured headline — a list of these repeats the same headline as many times as it has cards.
   * Omit it on a standalone status page, where the page title already names the course.
   */
  subject?: React.ReactNode
  /** The one action worth a primary button, or nothing when this reader has none that helps. */
  primaryAction?: RegistrationCardAction | null
  secondaryActions?: readonly RegistrationCardAction[]
  /** Facts under the actions: dates, grade, credits, when it was last checked. */
  meta?: React.ReactNode
}

const ActionButton: React.FC<{ action: RegistrationCardAction; isPrimary: boolean }> = ({
  action,
  isPrimary,
}) => {
  const variant = isPrimary ? BUTTON_PRIMARY : BUTTON_SECONDARY
  if (action.href) {
    return (
      <Link href={action.href} styledAsButton variant={variant} size="medium">
        {action.label}
      </Link>
    )
  }
  return (
    <Button
      variant={variant}
      size="medium"
      isLoading={action.isLoading ?? false}
      {...includeIf(action.onAct, { onClick: action.onAct })}
    >
      {action.label}
    </Button>
  )
}

export interface RegistrationActionsProps {
  primaryAction?: RegistrationCardAction | null | undefined
  secondaryActions?: readonly RegistrationCardAction[] | undefined
}

/**
 * The levers for one registration.
 *
 * Its own component so the card and the step list draw a state's actions the same way; a lever
 * that reads as a button on one surface and a link on the other is two states to the reader.
 */
export const RegistrationActions: React.FC<RegistrationActionsProps> = ({
  primaryAction,
  secondaryActions = [],
}) => {
  const actions = [...(primaryAction ? [primaryAction] : []), ...secondaryActions]
  if (actions.length === 0) {
    return null
  }
  return (
    <Row>
      {actions.map((action) => (
        <ActionButton key={action.key} action={action} isPrimary={action === primaryAction} />
      ))}
    </Row>
  )
}

/**
 * One registration's state, what it means, and what can be done about it.
 *
 * The one component for a registration shown as anything more than a badge, so a lever added to a
 * state appears on every surface that shows it rather than on the page that happened to get it.
 * Derive the actions with `failureActions` rather than choosing them per page. For the state alone
 * in a table cell use `RegistrationStatusBadge`.
 */
const RegistrationStatusCard: React.FC<RegistrationStatusCardProps> = ({
  state,
  headline,
  explanation,
  subject,
  primaryAction,
  secondaryActions = [],
  meta,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)

  const heading =
    state === "failed"
      ? t("heading-what-went-wrong")
      : state === "action-needed"
        ? t("heading-what-needs-to-happen")
        : null

  const body = <Stack gap="sm">{explanation}</Stack>

  return (
    <Stack>
      {subject ? (
        <Row justify="between">
          <h3 className={subheadingCss}>{subject}</h3>
          <RegistrationStatusBadge state={state}>{headline}</RegistrationStatusBadge>
        </Row>
      ) : (
        <RegistrationStatusHeadline state={state}>{headline}</RegistrationStatusHeadline>
      )}
      {heading === null ? (
        body
      ) : (
        <Infobox tone={registrationStatusTone[state]} heading={heading}>
          {body}
        </Infobox>
      )}
      <RegistrationActions primaryAction={primaryAction} secondaryActions={secondaryActions} />
      {meta ? <Stack gap="sm">{meta}</Stack> : null}
    </Stack>
  )
}

export default RegistrationStatusCard
