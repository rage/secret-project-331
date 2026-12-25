"use client"

import { useQuery } from "@tanstack/react-query"
import { useSelect } from "@wordpress/data"
import React, { useContext } from "react"

import { useLtiTranslation } from "@/components/lti/useLtiTranslation"
import CourseContext from "@/contexts/CourseContext"
import ExerciseBlockContext from "@/contexts/ExerciseBlockContext"
import PageContext from "@/contexts/PageContext"
import { getCmsLtiAvailableToolsOptions } from "@/generated/api/@tanstack/react-query.generated"
import { Button } from "@/shared-module/components"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"

const BLOCK_EDITOR_STORE = "core/block-editor"

interface BlockTreeSelectors {
  getBlockCount: (rootClientId: string) => number
  getBlockRootClientId: (clientId: string) => string | null
}

interface LtiToolChoiceProps {
  taskClientId: string
  onChoose: () => void
}

/**
 * Makes the exercise one of an external tool. Shown only when the backend would accept it: in a
 * course that has tools, for an exercise that has only this task and has never been saved.
 */
const LtiToolChoice: React.FC<LtiToolChoiceProps> = ({ taskClientId, onChoose }) => {
  const { t } = useLtiTranslation()
  const courseId = useContext(CourseContext)?.courseId
  const savedBlocks = useContext(PageContext)?.page.content
  const { attributes: exercise, setAttributes: setExerciseAttributes } =
    useContext(ExerciseBlockContext)
  const isOnlyTask = useSelect(
    (select) => {
      const { getBlockCount, getBlockRootClientId } = select(
        BLOCK_EDITOR_STORE,
      ) as unknown as BlockTreeSelectors
      const slide = getBlockRootClientId(taskClientId)
      const slides = slide && getBlockRootClientId(slide)
      return Boolean(slide && slides && getBlockCount(slide) === 1 && getBlockCount(slides) === 1)
    },
    [taskClientId],
  )
  const isSaved =
    Array.isArray(savedBlocks) &&
    savedBlocks.some((block) => exercise && block?.attributes?.id === exercise.id)
  const canBeChosen = isOnlyTask && !isSaved
  const tools = useQuery(
    optionalGeneratedQueryOptions({
      value: courseId,
      enabled: canBeChosen,
      build: (id) => getCmsLtiAvailableToolsOptions({ path: { course_id: id } }),
    }),
  )

  if (!canBeChosen || !tools.data?.length) {
    return null
  }
  return (
    <Button
      variant="secondary"
      size="medium"
      onClick={() => {
        setExerciseAttributes({
          uses_lti_tool: true,
          limit_number_of_tries: false,
          needs_peer_review: false,
          needs_self_review: false,
          teacher_reviews_answer_after_locking: false,
        })
        onChoose()
      }}
    >
      {t("exercise-external-tool")}
    </Button>
  )
}

export default LtiToolChoice
