import { css } from "@emotion/css"
import React from "react"
import { Trans, useTranslation } from "react-i18next"

import { linkCss, sectionHeadingCss } from "./sectionStyles"

const VSCODE_EXTENSION_URL =
  "https://marketplace.visualstudio.com/items?itemName=moocfi.test-my-code"

const textCss = css`
  margin: 0;

  & + & {
    margin-top: var(--space-3);
  }
`

const stepsCss = css`
  margin: var(--space-3) 0;
  padding-left: var(--space-4-5);

  li + li {
    margin-top: var(--space-2);
  }
`

/** The extension's Marketplace page; `Trans` gives it its text. */
const ExtensionLink: React.FC<{ children?: React.ReactNode }> = ({ children }) => (
  <a className={linkCss} href={VSCODE_EXTENSION_URL} target="_blank" rel="noopener noreferrer">
    {children}
  </a>
)

/**
 * How to do an exercise that is solved in Visual Studio Code. The answer is sent from the
 * extension, never from this page, so there is nothing to upload here.
 */
const AnswerEditorExercise: React.FC = () => {
  const { t } = useTranslation()
  return (
    <section>
      <h3 className={sectionHeadingCss}>{t("vscode-heading")}</h3>
      <p className={textCss}>{t("vscode-intro")}</p>
      <ol className={stepsCss}>
        <li>
          <Trans
            i18nKey="vscode-step-install"
            components={{
              link: <ExtensionLink />,
            }}
          />
        </li>
        <li>{t("vscode-step-sign-in")}</li>
        <li>{t("vscode-step-open")}</li>
        <li>{t("vscode-step-send")}</li>
      </ol>
      <p className={textCss}>{t("vscode-refresh-for-result")}</p>
    </section>
  )
}

export default AnswerEditorExercise
