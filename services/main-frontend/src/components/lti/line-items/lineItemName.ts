import type { TFunction } from "i18next"

import type { LtiCourseLineItem } from "@/generated/api/types.generated"

/** Names a line item by its exercise. The link's title can come from the tool, so it is never the name. */
export const lineItemName = (t: TFunction<"lti">, lineItem: LtiCourseLineItem): string => {
  const name =
    lineItem.exercise_name.trim() || t("line-item-unnamed-exercise", { label: lineItem.link_title })
  return lineItem.exercise_id ? name : t("line-item-removed-exercise", { name })
}
