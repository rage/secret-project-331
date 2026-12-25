"use client"

import { useQuery } from "@tanstack/react-query"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { listLtiCourseLineItemsOptions } from "@/generated/api/@tanstack/react-query.generated"
import type { LtiCourseLineItem } from "@/generated/api/types.generated"
import { Dialog, QueryResult, SectionCard } from "@/shared-module/components"

import { lineItemName } from "./lineItemName"
import LineItemTable from "./LineItemTable"
import ScoreLog from "./ScoreLog"

interface CourseLineItemsProps {
  courseId: string
}

/** Line items of external tools. */
const CourseLineItems: React.FC<CourseLineItemsProps> = ({ courseId }) => {
  const { t } = useTranslation(LTI_NS)
  const lineItemsQuery = useQuery(listLtiCourseLineItemsOptions({ path: { course_id: courseId } }))
  const [shown, setShown] = useState<LtiCourseLineItem | null>(null)

  return (
    <SectionCard title={t("line-item-title")}>
      <p>{t("line-item-description")}</p>
      <QueryResult query={lineItemsQuery} emptyFallback={<p>{t("line-item-none")}</p>}>
        {(lineItems) => (
          <LineItemTable
            lineItems={lineItems}
            caption={t("line-item-title")}
            onShowLog={setShown}
          />
        )}
      </QueryResult>
      <Dialog
        open={shown !== null}
        onClose={() => setShown(null)}
        size="wide"
        title={t("line-item-log-title")}
        description={shown ? lineItemName(t, shown) : undefined}
      >
        {shown && <ScoreLog courseId={courseId} lineItemId={shown.id} />}
      </Dialog>
    </SectionCard>
  )
}

export default CourseLineItems
