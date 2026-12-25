"use client"

/* oxlint-disable i18next/no-literal-string */
import type { ComponentType } from "react"
import { useEffect } from "react"
import { v4 } from "uuid"

import type { BlockConfiguration, BlockEditProps } from "@/utils/Gutenberg/types"

import { MOOCFI_CATEGORY_SLUG } from "../../utils/Gutenberg/modifyGutenbergCategories"
import ExerciseEditor from "./ExerciseEditor"
import ExerciseSave from "./ExerciseSave"

export interface ExerciseAttributes {
  id: string
  name: string
  score_maximum: number
  max_tries_per_slide?: number | undefined
  limit_number_of_tries: boolean
  needs_peer_review: boolean
  needs_self_review: boolean
  peer_or_self_review_config: string
  peer_or_self_review_questions_config: string
  use_course_default_peer_review: boolean
  teacher_reviews_answer_after_locking?: boolean
  /** Whether an external LTI tool provides the exercise. Never changes after the first save. */
  uses_lti_tool?: boolean
  /** The exercise's own deadline as an ISO timestamp; absent to use the chapter's. */
  deadline?: string | undefined
}

/**
 * How the exercise block works:
 * The exercise block is the most complicated block in the system. This complexity is not accidental, but rather a result of the requirements for this block.
 *
 * ## TODO: decribe the inner blocks structure (https://github.com/WordPress/gutenberg/issues/6808)
 *
 * ## TODO: describe how attributes are handled: normalization and denormalization
 */
const ExerciseConfiguration: BlockConfiguration<ExerciseAttributes> = {
  apiVersion: 3,
  title: "Exercise",
  description: "Exercise",
  // Enforce exercise can't be InnerBlock - https://github.com/WordPress/gutenberg/issues/7845
  parent: ["core/post-content"],
  category: MOOCFI_CATEGORY_SLUG,
  attributes: {
    id: {
      type: "string",
      default: undefined,
    },
    name: {
      type: "string",
      default: "",
    },
    score_maximum: {
      type: "number",
      default: 1,
    },
    max_tries_per_slide: {
      type: "number",
      default: undefined,
    },
    limit_number_of_tries: {
      type: "boolean",
      default: false,
    },
    needs_peer_review: {
      type: "boolean",
      default: false,
    },
    needs_self_review: {
      type: "boolean",
      default: false,
    },
    peer_or_self_review_config: {
      type: "string",
      default: "null",
    },
    peer_or_self_review_questions_config: {
      type: "string",
      default: "null",
    },
    use_course_default_peer_review: {
      type: "boolean",
      default: false,
    },
    teacher_reviews_answer_after_locking: {
      type: "boolean",
      default: true,
    },
    uses_lti_tool: {
      type: "boolean",
      default: false,
    },
    deadline: {
      type: "string",
      default: undefined,
    },
  },
  allowedBlocks: ["moocfi/exercise-settings", "moocfi/exercise-slides"],
  innerBlocksArea: {
    template: [
      ["moocfi/exercise-settings", {}],
      ["moocfi/exercise-slides", {}],
    ],
    templateLock: "all",
  },
  edit: enforceExerciseIdDefined(ExerciseEditor),
  save: ExerciseSave,
}

const DEFAULT_DISPLAY_NAME = "Component"

/**
 * Wrapper to set attributes.exercise_id before rendering
 * @param WrappedComponent
 */
function enforceExerciseIdDefined(
  WrappedComponent: ComponentType<React.PropsWithChildren<BlockEditProps<ExerciseAttributes>>>,
): ComponentType<React.PropsWithChildren<BlockEditProps<ExerciseAttributes>>> {
  // Name to display in React Dev tools
  const displayName = WrappedComponent.displayName || WrappedComponent.name || DEFAULT_DISPLAY_NAME
  // oxlint-disable-next-line unicorn/consistent-function-scoping -- closes over WrappedComponent; cannot be hoisted
  const InnerComponent = (props: BlockEditProps<ExerciseAttributes>) => {
    const { attributes, setAttributes } = props

    useEffect(() => {
      if (!attributes.id) {
        const id = v4()
        setAttributes({ id })
      }
    }, [attributes.id, setAttributes])

    if (!props.attributes.id) {
      return null
    }

    return <WrappedComponent {...props} />
  }

  InnerComponent.displayName = displayName
  return InnerComponent
}

export default ExerciseConfiguration
