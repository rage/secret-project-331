"use client"

import type { Preview } from "@storybook/react-vite"
import i18next, { use as i18nextUse } from "i18next"
import { I18nextProvider, initReactI18next } from "react-i18next"

import errorsEn from "../src/shared-module/common/locales/en/errors.json"
import sharedModuleEn from "../src/shared-module/common/locales/en/shared-module.json"
import { tokensGlobal } from "../src/shared-module/components"

if (!i18next.isInitialized) {
  void i18nextUse(initReactI18next).init({
    lng: "en",
    fallbackLng: "en",
    fallbackNS: "shared-module",
    interpolation: { escapeValue: false },
    resources: {
      en: {
        "shared-module": sharedModuleEn,
        errors: errorsEn,
        translation: {
          "story.dateTime.default": "Default",
          "story.dateTime.disabled": "Disabled",
          "story.dateTime.invalid": "Invalid",
          "story.dateTime.invalidMessage": "Date and time are required",
          "story.dateTime.playgroundLabel": "Publish at",
          "story.time.default": "Default",
          "story.time.disabled": "Disabled",
          "story.time.invalid": "Invalid",
          "story.time.invalidMessage": "Time is required",
          "story.time.playgroundLabel": "Start time",
        },
      },
    },
  })
}

const preview: Preview = {
  decorators: [
    (Story) => (
      <I18nextProvider i18n={i18next}>
        <Story />
      </I18nextProvider>
    ),
  ],
  parameters: {
    controls: {
      matchers: {
        color: /(background|color)$/i,
        date: /Date$/i,
      },
    },
    docs: { toc: true },
  },

  tags: ["autodocs"],
}

export default preview

void tokensGlobal
