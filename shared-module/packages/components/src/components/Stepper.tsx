"use client"

import { css, cx } from "@emotion/css"
import type React from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { CheckIcon } from "./primitives/CheckIcon"

/** `skipped` is a step the flow passed over because an earlier answer made it unnecessary. */
export type StepState = "done" | "current" | "upcoming" | "skipped"

export interface StepperStep {
  label: string
  /**
   * Overrides the state derived from `currentStep`, e.g. to mark a later step as done or an
   * earlier one as skipped.
   */
  state?: StepState
  /**
   * What was settled at this step, shown under the label of a done or skipped step, such as
   * "Not on the list". Ignored on the current and upcoming steps.
   */
  answer?: React.ReactNode
}

export interface StepperProps {
  steps: readonly StepperStep[]
  /** Zero-based index of the current step. Earlier steps are done, later ones upcoming. */
  currentStep: number
  /** Accessible name of the list. */
  "aria-label"?: string | undefined
  className?: string
  "data-testid"?: string | undefined
}

const DONE = "done" as const
const CURRENT = "current" as const
const UPCOMING = "upcoming" as const
const SKIPPED = "skipped" as const
const SKIPPED_SYMBOL = "–"

const CIRCLE_SIZE = "28px"

const listCss = css`
  display: flex;
  margin: 0;
  padding: 0;
  list-style: none;
`

const itemCss = css`
  position: relative;
  display: flex;
  flex: 1 1 0;
  flex-direction: column;
  align-items: center;
  gap: var(--space-3);
  min-width: 0;
  padding: 0 var(--space-2);
  font-size: var(--font-size-0);
  line-height: 1.35;
  text-align: center;
  overflow-wrap: anywhere;
  color: var(--stepper-fg);

  @media (min-width: 600px) {
    font-size: var(--font-size-1);
  }

  /* Connector from the previous circle's edge to this one's. */
  &:not(:first-child)::before {
    content: "";
    position: absolute;
    top: calc(${CIRCLE_SIZE} / 2 - 1px);
    left: calc(-50% + ${CIRCLE_SIZE} / 2 + var(--space-3));
    right: calc(50% + ${CIRCLE_SIZE} / 2 + var(--space-3));
    height: 2px;
    border-radius: 1px;
    background: var(--stepper-connector);
  }
`

const circleCss = css`
  display: grid;
  place-items: center;
  box-sizing: border-box;
  width: ${CIRCLE_SIZE};
  height: ${CIRCLE_SIZE};
  border: 2px solid var(--stepper-circle-border);
  border-radius: 50%;
  background: var(--stepper-circle-surface);
  color: var(--stepper-circle-fg);
  font-size: var(--font-size-1);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
`

const joinedItemCss = css`
  &:not(:first-child)::before {
    background: var(--stepper-connector-reached);
  }
`

const doneItemCss = css`
  color: var(--stepper-fg-reached);
`

const doneCircleCss = css`
  border-color: var(--stepper-reached);
  background: var(--stepper-reached);
  color: var(--stepper-done-fg);
  font-size: 14px;
`

const currentItemCss = css`
  color: var(--stepper-fg-reached);
  font-weight: 600;
`

const currentCircleCss = css`
  border-color: var(--stepper-reached);
  color: var(--stepper-current-fg);
  box-shadow: 0 0 0 3px var(--stepper-current-halo);
`

const skippedCircleCss = css`
  border-style: dashed;
`

const answerCss = css`
  display: block;
  margin-top: var(--space-1);
  color: var(--stepper-answer-fg);
  font-size: var(--font-size-0);
  font-weight: 400;
`

function resolveStepState(step: StepperStep, index: number, currentStep: number): StepState {
  if (step.state) {
    return step.state
  }
  if (index < currentStep) {
    return DONE
  }
  return index === currentStep ? CURRENT : UPCOMING
}

function isReached(state: StepState): boolean {
  return state === DONE || state === CURRENT
}

/**
 * Numbered progress through a fixed sequence of steps: done steps show a check, skipped ones a
 * dashed circle, and the current one is outlined and bold. Display only; the page decides when to
 * move between steps.
 *
 * @example
 * <Stepper
 *   aria-label={t("steps")}
 *   currentStep={3}
 *   steps={[
 *     { label: t("find-the-person"), answer: t("not-on-the-list") },
 *     { label: t("check-the-enrollment"), answer: t("not-enrolled") },
 *     { label: t("check-for-another-account"), state: "skipped", answer: t("not-needed") },
 *     { label: t("summary") },
 *   ]}
 * />
 */
export function Stepper({
  steps,
  currentStep,
  "aria-label": ariaLabel,
  className,
  "data-testid": dataTestId,
}: StepperProps) {
  const { t } = useTranslation("shared-module")
  const items = steps.map((step, index) => ({
    step,
    state: resolveStepState(step, index, currentStep),
  }))

  return (
    <ol aria-label={ariaLabel} className={cx(listCss, className)} data-testid={dataTestId}>
      {items.map(({ step, state }, index) => {
        const isDone = state === DONE
        const isCurrent = state === CURRENT
        const isSkipped = state === SKIPPED
        const previous = items[index - 1]?.state
        const isJoined = previous !== undefined && isReached(previous) && isReached(state)
        return (
          <li
            key={index}
            aria-current={isCurrent ? "step" : undefined}
            className={cx(
              itemCss,
              isJoined && joinedItemCss,
              isDone && doneItemCss,
              isCurrent && currentItemCss,
            )}
            data-state={state}
          >
            <span
              aria-hidden="true"
              className={cx(
                circleCss,
                isDone && doneCircleCss,
                isCurrent && currentCircleCss,
                isSkipped && skippedCircleCss,
              )}
            >
              {isDone ? <CheckIcon /> : isSkipped ? SKIPPED_SYMBOL : index + 1}
            </span>
            <span>
              {step.label}
              {isDone && <VisuallyHidden> ({t("stepper.completed")})</VisuallyHidden>}
              {isSkipped && <VisuallyHidden> ({t("stepper.notNeeded")})</VisuallyHidden>}
              {(isDone || isSkipped) && step.answer !== undefined && (
                <span className={answerCss}>{step.answer}</span>
              )}
            </span>
          </li>
        )
      })}
    </ol>
  )
}
