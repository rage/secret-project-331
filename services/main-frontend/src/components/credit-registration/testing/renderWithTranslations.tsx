"use client"

import { render } from "@testing-library/react"
import { createInstance } from "i18next"
import type React from "react"
import { I18nextProvider, initReactI18next } from "react-i18next"

import creditRegistration from "@/shared-module/common/locales/en/credit-registration.json"
import errors from "@/shared-module/common/locales/en/errors.json"
import mainFrontend from "@/shared-module/common/locales/en/main-frontend.json"
import sharedModule from "@/shared-module/common/locales/en/shared-module.json"

import { CREDIT_REGISTRATION_NS } from "../constants"

const i18n = createInstance()
void i18n.use(initReactI18next).init({
  lng: "en",
  fallbackLng: "en",
  ns: ["main-frontend", CREDIT_REGISTRATION_NS, "shared-module", "errors"],
  defaultNS: "main-frontend",
  fallbackNS: ["main-frontend", "shared-module", "errors"],
  resources: {
    en: {
      "main-frontend": mainFrontend,
      [CREDIT_REGISTRATION_NS]: creditRegistration,
      "shared-module": sharedModule,
      errors,
    },
  },
  interpolation: { escapeValue: false },
  react: { useSuspense: false },
})

/** `render` under a real English i18next instance with the namespaces the credit-registration UI reads. Initializes synchronously because the resources are bundled. */
export const renderWithTranslations = (ui: React.ReactElement): ReturnType<typeof render> =>
  render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>)
