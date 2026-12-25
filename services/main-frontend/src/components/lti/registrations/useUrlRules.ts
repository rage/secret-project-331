import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { isWebUrl } from "@/shared-module/common/utils/validation"

/** The form rules of required texts and web addresses in a registration. */
export default function useUrlRules() {
  const { t } = useTranslation(LTI_NS)
  return {
    text: {
      validate: (value: string) => value.trim() !== "" || t("registration-required"),
    },
    url: {
      validate: (value: string) => {
        if (value.trim() === "") {
          return t("registration-required")
        }
        return isWebUrl(value) || t("registration-invalid-url")
      },
    },
    optionalUrl: {
      validate: (value: string) =>
        value.trim() === "" || isWebUrl(value) || t("registration-invalid-url"),
    },
  }
}
