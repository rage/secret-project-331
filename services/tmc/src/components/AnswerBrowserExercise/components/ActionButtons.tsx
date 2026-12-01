import { css } from "@emotion/css"
import { Play, Stop } from "@vectopus/atlas-icons-react"
import React, { useId } from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"

import { hintCss } from "../styles"

const rowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  margin: var(--space-4) 0;
`

const resetCss = css`
  margin-left: auto;
`

interface ActionButtonsProps {
  /** Loading Python or running the program: Run turns into Stop. */
  isRunning: boolean
  runDisabled: boolean
  testDisabled: boolean
  testInProgress: boolean
  /** The exercise has no browser tests this file can run. */
  testUnavailable: boolean
  onRun: () => void
  onStop: () => void
  onTest: () => void
  /** Omitted when there is no starting code to reset to. */
  onReset?: (() => void) | undefined
  resetDisabled: boolean
  testButtonRef: React.Ref<HTMLButtonElement>
}

export const ActionButtons: React.FC<ActionButtonsProps> = (p) => {
  const { t } = useTranslation()
  const unavailableHintId = useId()
  return (
    <>
      <div className={rowCss}>
        {/* One element for Run and Stop, so focus stays on it when it changes. */}
        <Button
          variant="secondary"
          size="small"
          icon={p.isRunning ? <Stop size={14} /> : <Play size={14} />}
          disabled={!p.isRunning && p.runDisabled}
          onPress={p.isRunning ? p.onStop : p.onRun}
          data-testid={p.isRunning ? "stop-btn" : "run-btn"}
        >
          {p.isRunning ? t("stop") : t("run")}
        </Button>
        <Button
          ref={p.testButtonRef}
          variant="secondary"
          size="small"
          disabled={p.testDisabled}
          isLoading={p.testInProgress}
          onPress={p.onTest}
          data-testid="test-btn"
          {...(p.testUnavailable ? { "aria-describedby": unavailableHintId } : {})}
        >
          {t("test")}
        </Button>
        {p.onReset !== undefined && (
          <Button
            className={resetCss}
            variant="tertiary"
            size="small"
            disabled={p.resetDisabled}
            onPress={p.onReset}
            data-testid="reset-btn"
          >
            {t("reset")}
          </Button>
        )}
      </div>
      {p.testUnavailable && (
        <p id={unavailableHintId} className={hintCss}>
          {t("tests-unavailable")}
        </p>
      )}
    </>
  )
}
