import { css } from "@emotion/css"
import React from "react"
import { Tab, TabList, TabPanel, Tabs } from "react-aria-components"
import { useTranslation } from "react-i18next"

const ANSWER_TAB = "answer"
const MODEL_SOLUTION_TAB = "model-solution"

/** Below this iframe width the two tabs share the row evenly and their labels may wrap. */
const NARROW_MAX_WIDTH_PX = 479.98

// The look of main-frontend's components/Tabs, which this service cannot import.
const tabListCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-bottom: var(--space-4);
  padding: 4px;
  background: var(--color-gray-75);
  border: 1px solid var(--color-gray-100);
  border-radius: 8px;

  @media (max-width: ${NARROW_MAX_WIDTH_PX}px) {
    flex-wrap: nowrap;
  }
`

const tabCss = css`
  flex: 0 1 auto;
  min-height: var(--control-height-md);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  color: var(--color-gray-500);
  font-weight: 500;
  cursor: pointer;
  outline: none;
  transition: all 0.15s ease;

  &[data-hovered]:not([data-selected]) {
    color: var(--color-gray-700);
    background: rgb(255 255 255 / 0.5);
  }

  &[data-selected] {
    background: var(--color-clear-50);
    color: var(--color-green-700);
    font-weight: 600;
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.08),
      0 1px 2px rgb(0 0 0 / 0.06);
  }

  &[data-focus-visible] {
    outline: 2px solid var(--color-green-400);
    outline-offset: 2px;
  }

  @media (max-width: ${NARROW_MAX_WIDTH_PX}px) {
    flex: 1 1 0;
    min-width: 0;
    text-align: center;
    line-height: 1.3;
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

const panelCss = css`
  &[data-focus-visible] {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`

/** The student's answer and the revealed model solution, one at a time. */
const SubmissionTabs: React.FC<{ answer: React.ReactNode; modelSolution: React.ReactNode }> = ({
  answer,
  modelSolution,
}) => {
  const { t } = useTranslation()
  return (
    <Tabs defaultSelectedKey={ANSWER_TAB}>
      <TabList className={tabListCss} aria-label={t("submission-tabs-label")}>
        <Tab id={ANSWER_TAB} className={tabCss}>
          {t("your-answer")}
        </Tab>
        <Tab id={MODEL_SOLUTION_TAB} className={tabCss}>
          {t("model-solution")}
        </Tab>
      </TabList>
      <TabPanel id={ANSWER_TAB} className={panelCss}>
        {answer}
      </TabPanel>
      <TabPanel id={MODEL_SOLUTION_TAB} className={panelCss}>
        {modelSolution}
      </TabPanel>
    </Tabs>
  )
}

export default SubmissionTabs
