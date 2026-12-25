"use client"

import { css } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import { useAtomValue } from "jotai"
import React from "react"
import { useTranslation } from "react-i18next"

import ToolOpener from "@/components/course-material/ContentRenderer/moocfi/LtiToolBlock/ToolOpener"
import { LTI_NS } from "@/components/lti/constants"
import { getLtiToolOfExercise } from "@/generated/api/sdk.generated"
import type { LtiToolOnPage } from "@/generated/api/types.generated"
import { isAppApiError } from "@/shared-module/common/errors/AppApiError"
import { QueryResult } from "@/shared-module/components"
import { materialSettingsAtom } from "@/state/course-material/selectors"

/** The exercise's tool, or `null` if it has none, for example because the tool was removed. */
const fetchTool = async (exerciseId: string): Promise<LtiToolOnPage | null> => {
  try {
    return await getLtiToolOfExercise({ path: { exercise_id: exerciseId } })
  } catch (error) {
    if (isAppApiError(error) && error.status === 404) {
      return null
    }
    throw error
  }
}

/** Opens the external tool that provides an exercise. */
const LtiExerciseTool: React.FC<{ exerciseId: string }> = ({ exerciseId }) => {
  const { t } = useTranslation(LTI_NS)
  // In the key because enrolling on the page can let the learner open the tool.
  const takenCourseId = useAtomValue(materialSettingsAtom)?.current_course_id
  const toolQuery = useQuery({
    queryKey: ["lti-tool-of-exercise", exerciseId, takenCourseId],
    queryFn: () => fetchTool(exerciseId),
  })

  return (
    <div
      className={css`
        margin: 1rem 0;
      `}
      data-testid="lti-exercise-tool"
    >
      <QueryResult query={toolQuery} treatEmptyAsData>
        {(tool) =>
          tool ? (
            <>
              {tool.description && <p>{tool.description}</p>}
              <ToolOpener tool={tool} />
            </>
          ) : (
            <p>{t("tool-block-unavailable")}</p>
          )
        }
      </QueryResult>
    </div>
  )
}

export default LtiExerciseTool
