import { deepStrictEqual } from "assert"

import type { CmsPageUpdate } from "@/generated/api"

import type { ExerciseAttributes } from "../../src/blocks/Exercise"
import type { ExerciseSlideAttributes } from "../../src/blocks/Exercise/ExerciseSlide/ExerciseSlideEditor"
import type { ExerciseTaskAttributes } from "../../src/blocks/Exercise/ExerciseTask/ExerciseTaskEditor"
import type { UnnormalizedDocument } from "../../src/utils/documentSchemaProcessor"
import { denormalizeDocument, normalizeDocument } from "../../src/utils/documentSchemaProcessor"

const exampleCMSPageUpdate: CmsPageUpdate = {
  content: [
    {
      name: "moocfi/pages-in-part",
      isValid: true,
      clientId: "a2c2536b-4a28-41bd-a8f2-2541f5e8d650",
      attributes: {
        hidden: false,
      },
      innerBlocks: [],
    },
    {
      name: "core/paragraph",
      isValid: true,
      clientId: "c484685c-addf-49d6-a8aa-0efc5bc91d83",
      attributes: {
        align: "center",
        content: "Example paragraph",
        dropCap: false,
      },
      innerBlocks: [],
    },
    {
      name: "moocfi/exercise",
      isValid: true,
      clientId: "f5a4fa5c-68da-4fdb-9d16-e79d8c39c125",
      attributes: {
        id: "dd46fb67-d168-4554-b912-0018f812166d",
      },
      innerBlocks: [],
    },
    {
      name: "moocfi/exercises-in-part",
      isValid: true,
      clientId: "97ae4d17-ff8c-4a85-abb3-4089bb44423d",
      attributes: {
        hidden: false,
      },
      innerBlocks: [],
    },
  ],
  exercises: [
    {
      id: "dd46fb67-d168-4554-b912-0018f812166d",
      name: "exercise",
      order_number: 0,
      score_maximum: 5,
      max_tries_per_slide: 72,
      limit_number_of_tries: true,
      deadline: null,
      needs_peer_review: true,
      needs_self_review: false,
      peer_or_self_review_config: {
        id: "f0ae5814-927d-4a38-a0c0-db66f08c2bee",
        course_id: "",
        exercise_id: "dd46fb67-d168-4554-b912-0018f812166d",
        processing_strategy: "AutomaticallyGradeOrManualReviewByAverage",
        accepting_threshold: 0.5,
        peer_reviews_to_give: 1,
        peer_reviews_to_receive: 1,
        points_are_all_or_nothing: true,
        review_instructions: [
          {
            name: "core/paragraph",
            isValid: true,
            clientId: "2450740e-231e-40fc-b18a-576e18b4242d",
            attributes: {
              align: "center",
              content: "These are additional instructions for the peer review or the self review",
              dropCap: false,
            },
            innerBlocks: [],
          },
        ],
        reset_answer_if_zero_points_from_review: false,
      },
      peer_or_self_review_questions: [
        {
          id: "f3c8eadd-75ca-409f-b1c6-31db65701930",
          peer_or_self_review_config_id: "f0ae5814-927d-4a38-a0c0-db66f08c2bee",
          answer_required: true,
          order_number: 0,
          question: "how about...",
          question_type: "Essay",
          weight: 0.3,
        },
      ],
      teacher_reviews_answer_after_locking: true,
      uses_lti_tool: false,
      use_course_default_peer_or_self_review_config: false,
    },
  ],
  exercise_slides: [
    {
      id: "a9d527a3-2728-4ca2-bd6f-f443914d8052",
      exercise_id: "dd46fb67-d168-4554-b912-0018f812166d",
      order_number: 0,
    },
  ],
  exercise_tasks: [
    {
      id: "b5d31a4f-2720-4582-93e7-13c4c0c2a9df",
      exercise_slide_id: "a9d527a3-2728-4ca2-bd6f-f443914d8052",
      assignment: [
        {
          name: "core/paragraph",
          isValid: true,
          clientId: "c484685c-addf-49d6-a8aa-0efc5bc91d83",
          attributes: {
            align: "center",
            content: "Example assignment",
            dropCap: false,
          },
          innerBlocks: [],
        },
      ],
      order_number: 0,
      exercise_type: "quizzes",
      private_spec: {
        options: ["a", "b", "c"],
      },
      private_spec_files: ["e6d6b3ba-6f4e-4f2e-9c1f-3d1a4f2b8a11"],
      repository_exercise_id: null,
    },
  ],
  url_path: "/path/to/page",
  title: "Example page",
  chapter_id: "babb2322-8bdf-417f-be05-89b2263f4851",
  hidden: false,
}

// Doing this separately so that we get type errors when the type changes
const exampleUnnormalizedDocumentExerciseAttributes: ExerciseAttributes = {
  id: "dd46fb67-d168-4554-b912-0018f812166d",
  name: "exercise",
  score_maximum: 5,
  max_tries_per_slide: 72,
  limit_number_of_tries: true,
  needs_peer_review: true,
  needs_self_review: false,
  peer_or_self_review_config:
    '[{"id":"f0ae5814-927d-4a38-a0c0-db66f08c2bee","course_id":"","exercise_id":"dd46fb67-d168-4554-b912-0018f812166d","processing_strategy":"AutomaticallyGradeOrManualReviewByAverage","accepting_threshold":"0.5","peer_reviews_to_give":"1","peer_reviews_to_receive":"1"}]',
  peer_or_self_review_questions_config:
    '[{"id":"f3c8eadd-75ca-409f-b1c6-31db65701930","peer_or_self_review_config_id":"f0ae5814-927d-4a38-a0c0-db66f08c2bee","answer_required":"true","order_number":"0","question":"how about...","question_type":"Essay","weight":0}]',
  teacher_reviews_answer_after_locking: true,
  uses_lti_tool: false,
  use_course_default_peer_review: false,
}

// Doing this separately so that we get type errors when the type changes
const exampleUnnormalizedDocumentExerciseSlideAttributes: ExerciseSlideAttributes = {
  id: "a9d527a3-2728-4ca2-bd6f-f443914d8052",
  order_number: 0,
}

// Doing this separately so that we get type errors when the type changes
const exampleUnnormalizedDocumentExerciseTaskAttributes: ExerciseTaskAttributes = {
  id: "b5d31a4f-2720-4582-93e7-13c4c0c2a9df",
  exercise_type: "quizzes",
  private_spec: '{"options":["a","b","c"]}',
  private_spec_files: [],
  repository_exercise_id: null,
  show_editor: false,
  order_number: 0,
}

const exampleUnnormalizedDocument: UnnormalizedDocument = {
  content: [
    {
      name: "moocfi/pages-in-part",
      isValid: true,
      clientId: "a2c2536b-4a28-41bd-a8f2-2541f5e8d650",
      attributes: { hidden: false },
      innerBlocks: [],
    },
    {
      name: "core/paragraph",
      isValid: true,
      clientId: "c484685c-addf-49d6-a8aa-0efc5bc91d83",
      attributes: { align: "center", content: "Example paragraph", dropCap: false },
      innerBlocks: [],
    },
    {
      name: "moocfi/exercise",
      isValid: true,
      clientId: "f5a4fa5c-68da-4fdb-9d16-e79d8c39c125",
      attributes: exampleUnnormalizedDocumentExerciseAttributes,
      innerBlocks: [
        {
          name: "moocfi/exercise-settings",
          isValid: true,
          clientId: "be53c60f-1476-585e-9def-4cae02ae20da",
          attributes: {},
          innerBlocks: [],
        },
        {
          name: "moocfi/exercise-slides",
          isValid: true,
          clientId: "c68d8f6e-a3de-5fbf-bf86-04d68ba5aad1",
          attributes: {},
          innerBlocks: [
            {
              // When denormalizing in tests, this is inferred from exercise slide id so that the whole operation is reversible
              clientId: "a9d527a3-2728-4ca2-bd6f-f443914d8052",
              name: "moocfi/exercise-slide",
              attributes: exampleUnnormalizedDocumentExerciseSlideAttributes,
              isValid: true,
              innerBlocks: [
                {
                  // When denormalizing in tests, this is inferred from exercise task id so that the whole operation is reversible
                  clientId: "b5d31a4f-2720-4582-93e7-13c4c0c2a9df",
                  name: "moocfi/exercise-task",
                  attributes: exampleUnnormalizedDocumentExerciseTaskAttributes,
                  isValid: true,
                  innerBlocks: [
                    {
                      name: "core/paragraph",
                      isValid: true,
                      clientId: "c484685c-addf-49d6-a8aa-0efc5bc91d83",
                      attributes: {
                        align: "center",
                        content: "Example assignment",
                        dropCap: false,
                      },
                      innerBlocks: [],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    },
    {
      name: "moocfi/exercises-in-part",
      isValid: true,
      clientId: "97ae4d17-ff8c-4a85-abb3-4089bb44423d",
      attributes: { hidden: false },
      innerBlocks: [],
    },
  ],
  title: "Example page",
  urlPath: "/path/to/page",
  chapterId: "babb2322-8bdf-417f-be05-89b2263f4851",
  hidden: false,
}

test("We get the original document if we first denormalize and then normalize", () => {
  const res = normalizeDocument(denormalizeDocument(exampleCMSPageUpdate))
  deepStrictEqual(res, exampleCMSPageUpdate)
})

test("We get the original document if we first normalize and then denormalize", () => {
  const res = denormalizeDocument(normalizeDocument(exampleUnnormalizedDocument))
  deepStrictEqual(res, exampleUnnormalizedDocument)
})

test("An exercise of an external tool keeps its kind and its link", () => {
  const page: CmsPageUpdate = {
    ...exampleCMSPageUpdate,
    exercises: exampleCMSPageUpdate.exercises.map((exercise) => ({
      ...exercise,
      uses_lti_tool: true,
    })),
    exercise_tasks: exampleCMSPageUpdate.exercise_tasks.map((task) => ({
      ...task,
      exercise_type: "lti-tool",
      private_spec: { lti_tool_resource_link_id: "4c3bd9f1-5c5c-4b0a-8f0e-0d6a3c1f7a55" },
      private_spec_files: [],
    })),
  }
  deepStrictEqual(normalizeDocument(denormalizeDocument(page)), page)
})
