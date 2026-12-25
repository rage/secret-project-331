import "i18next"
import type ownTranslations from "@/shared-module/common/locales/en/cms.json"
import type errors from "@/shared-module/common/locales/en/errors.json"
import type lti from "@/shared-module/common/locales/en/lti.json"
import type sharedModule from "@/shared-module/common/locales/en/shared-module.json"

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "cms"
    fallbackNS: "shared-module"
    resources: {
      cms: typeof ownTranslations
      lti: typeof lti
      "shared-module": typeof sharedModule
      errors: typeof errors
    }
    allowObjectInHTMLChildren: true
  }

  type Trans = string // typeof Reacti18Next.Trans
}
