import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"

import type { PlatformStatus } from "./formValues"
import useRegistrationStateLabel from "./useRegistrationStateLabel"

export default function usePlatformStatusLabel() {
  const { t } = useTranslation(LTI_NS)
  const stateLabel = useRegistrationStateLabel()
  return (status: PlatformStatus) => {
    switch (status) {
      case "waiting_for_platform":
        return t("registration-state-waiting-platform")
      case "waiting_for_approval":
        return t("registration-state-waiting-approval")
      default:
        return stateLabel(status)
    }
  }
}
