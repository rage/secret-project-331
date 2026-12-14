"use client"

import { css } from "@emotion/css"
import { useTranslation } from "react-i18next"

import {
  formatFraction,
  Legend,
  Meter,
  METER_KIND,
  METER_TRACK_TONE,
  TONE,
  Tooltip,
} from "@/shared-module/components"

import type { ChartExplanation } from "./progressText"
import { CHART_PART_TONE, helpButtonCss } from "./progressTheme"

export interface ExercisesMeterProps {
  exercisesAttempted: number | null
  exercisesTotal: number | null
  label: string
  /** The threshold, marked on the bar; what is missing from it shows until it is reached. */
  required?: number
  /** What screen readers hear as the value. */
  valueText: string
  explanations: ChartExplanation[]
}

const METER_SIZE = "large" as const
const VERTICAL = "vertical" as const

/** The exercises-attempted bar with its count, and a "?" that explains its colors. */
const ExercisesMeter: React.FC<ExercisesMeterProps> = ({
  exercisesAttempted,
  exercisesTotal,
  label,
  required,
  valueText,
  explanations,
}) => {
  const { t, i18n } = useTranslation()
  const attempted = exercisesAttempted ?? 0
  const total = exercisesTotal ?? 0

  return (
    <div className={rootCss}>
      <Meter
        kind={METER_KIND.PROGRESS}
        tone={TONE.SUCCESS}
        trackTone={METER_TRACK_TONE.TINTED}
        size={METER_SIZE}
        label={label}
        value={attempted}
        // A module without exercises still needs a range for the role.
        maxValue={Math.max(total, 1)}
        valueLabel={valueText}
        valueText={formatFraction(attempted, total, i18n.language)}
        threshold={required ?? null}
        missingUntil={required ?? null}
      />
      <Tooltip aria-label={t("label-about-exercises-bar")} className={helpButtonCss}>
        <Legend
          orientation={VERTICAL}
          items={explanations.map((explanation) => ({
            key: explanation.part,
            label: <bdi>{explanation.text}</bdi>,
            tone: CHART_PART_TONE[explanation.part],
          }))}
        />
      </Tooltip>
    </div>
  )
}

export default ExercisesMeter

const rootCss = css`
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  text-align: start;
`
