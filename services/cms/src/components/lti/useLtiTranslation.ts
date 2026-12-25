import { useTranslation } from "react-i18next"

const LTI_NS = "lti"

/** Texts shared with the LTI pages of main-frontend. */
export function useLtiTranslation() {
  return useTranslation(LTI_NS)
}
