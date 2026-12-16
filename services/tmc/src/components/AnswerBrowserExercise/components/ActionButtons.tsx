import { css, cx } from "@emotion/css"
import { Play, Stop } from "@vectopus/atlas-icons-react"
import React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components/components/Button"
import { Infobox } from "@/shared-module/components/components/Infobox"
import { Spinner } from "@/shared-module/components/components/Spinner"

import { stateHintCss } from "../styles"

const PRIMARY = "primary" as const
const SECONDARY = "secondary" as const
type TestButtonVariant = typeof PRIMARY | typeof SECONDARY

/** Below this iframe width, Reset takes its own line so Run and Test never wrap. */
const NARROW_MAX_WIDTH_PX = 479.98

const rowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  margin-top: var(--space-4);
`

const resetSlotCss = css`
  margin-left: auto;

  @media (max-width: ${NARROW_MAX_WIDTH_PX}px) {
    display: flex;
    flex: 1 0 100%;
    justify-content: flex-end;
  }
`

/** Running tests is not being unavailable: the busy Test button keeps its variant's colors. */
function busyCss(variant: TestButtonVariant) {
  return css`
    &[aria-disabled="true"] {
      opacity: 1;
      background: var(--btn-${variant}-bg);
      border-color: var(--btn-${variant}-border);
      color: var(--btn-${variant}-fg);
    }
  `
}

const afterRowCss = css`
  margin-bottom: var(--space-4);
`

const noteCss = css`
  margin-top: var(--space-3);
`

interface ActionButtonsProps {
  /** Loading Python or running the program: Run turns into Stop. */
  isRunning: boolean
  /** The editor is still loading, so nothing can be pressed yet. */
  isEditorLoading: boolean
  /** The exercise has browser tests this file can run; without them there is no Test button. */
  canTest: boolean
  testInProgress: boolean
  onRun: () => void
  onStop: () => void
  onTest: () => void
  /** Omitted when there is no starting code to reset to. */
  onReset?: (() => void) | undefined
  resetDisabled: boolean
  testButtonRef: React.Ref<HTMLButtonElement>
  resetButtonRef: React.Ref<HTMLButtonElement>
}

/**
 * Run, Test and Reset under the editor. Test is the primary action, so Run, Test and the parent's
 * Submit read as a sequence. An unavailable Test stays focusable (see `disabledReason`), so the
 * host can still focus it when sending is blocked.
 */
export const ActionButtons: React.FC<ActionButtonsProps> = (p) => {
  const { t } = useTranslation()
  const loadingReason = p.isEditorLoading ? t("waiting-for-content") : undefined
  const testUnavailableReason = p.isEditorLoading
    ? t("waiting-for-content")
    : p.isRunning
      ? t("test-unavailable-while-running")
      : undefined
  const testButtonVariant = testUnavailableReason === undefined ? PRIMARY : SECONDARY
  return (
    <div className={afterRowCss}>
      <div className={rowCss}>
        {/* One element for Run and Stop, so focus stays on it when it changes. */}
        <Button
          variant="secondary"
          size="medium"
          icon={p.isRunning ? <Stop size={16} /> : <Play size={16} />}
          disabled={!p.isRunning && p.testInProgress}
          disabledReason={loadingReason}
          onPress={p.isRunning ? p.onStop : p.onRun}
          data-testid={p.isRunning ? "stop-btn" : "run-btn"}
        >
          {p.isRunning ? t("stop") : t("run")}
        </Button>
        {p.canTest && (
          <Button
            ref={p.testButtonRef}
            className={cx(p.testInProgress && busyCss(testButtonVariant))}
            variant={testButtonVariant}
            size="medium"
            // oxlint-disable-next-line i18next/no-literal-string -- spinner tone
            icon={p.testInProgress ? <Spinner size="sm" tone="current" /> : undefined}
            disabledReason={p.testInProgress ? t("running-tests") : testUnavailableReason}
            onPress={p.onTest}
            data-testid="test-btn"
          >
            {t("test")}
          </Button>
        )}
        {p.onReset !== undefined && (
          <span className={resetSlotCss}>
            <Button
              ref={p.resetButtonRef}
              variant="tertiary"
              size="medium"
              disabled={p.resetDisabled}
              disabledReason={loadingReason}
              onPress={p.onReset}
              data-testid="reset-btn"
            >
              {t("reset")}
            </Button>
          </span>
        )}
      </div>
      {p.canTest && p.isRunning && (
        <p className={stateHintCss}>{t("test-unavailable-while-running")}</p>
      )}
      {!p.canTest && (
        // oxlint-disable-next-line i18next/no-literal-string -- tone name
        <Infobox className={noteCss} tone="neutral">
          {t("tests-unavailable")}
        </Infobox>
      )}
    </div>
  )
}
