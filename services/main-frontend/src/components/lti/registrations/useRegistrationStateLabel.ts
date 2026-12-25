import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiRegistrationState } from "@/generated/api/types.generated"

export default function useRegistrationStateLabel() {
  const { t } = useTranslation(LTI_NS)
  return (state: LtiRegistrationState) => {
    switch (state) {
      case "active":
        return t("registration-state-active")
      case "inactive":
        return t("registration-state-inactive")
      case "pending":
        return t("registration-state-pending")
    }
  }
}
