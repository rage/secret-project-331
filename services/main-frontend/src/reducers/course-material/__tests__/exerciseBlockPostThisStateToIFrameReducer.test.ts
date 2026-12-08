import type {
  CourseMaterialExercise,
  CourseMaterialExerciseTask,
} from "@/generated/course-material-api/types.generated"

import exerciseBlockPostThisStateToIFrameReducer from "../exerciseBlockPostThisStateToIFrameReducer"

function downloadedExercise(
  task: Partial<CourseMaterialExerciseTask>,
  exercise?: { course_id: string | null },
): CourseMaterialExercise {
  return {
    exercise: exercise ?? { course_id: "course-1" },
    current_exercise_slide: {
      exercise_tasks: [
        {
          id: "task-1",
          order_number: 0,
          exercise_service_slug: "quizzes",
          public_spec: { public: true },
          pseudonumous_user_id: "pseudonymous-1",
          ...task,
        },
      ],
    },
    user_course_instance_exercise_service_variables: [],
  } as unknown as CourseMaterialExercise
}

const SUBMISSION = { data_json: { selected: "a" } }
const GRADING = {
  grading_progress: "FullyGraded",
  unscaled_score_given: 1,
  unscaled_score_maximum: 1,
  feedback_text: null,
  feedback_json: null,
}

function download(
  task: Partial<CourseMaterialExerciseTask>,
  {
    signedIn = true,
    isEnrolled = true,
    exercise,
  }: { signedIn?: boolean; isEnrolled?: boolean; exercise?: { course_id: string | null } } = {},
) {
  return {
    type: "exerciseDownloaded" as const,
    payload: downloadedExercise(task, exercise),
    signedIn,
    isEnrolled,
    isChapterLocked: false,
  }
}

describe("exerciseBlockPostThisStateToIFrameReducer", () => {
  it("takes grading from a refetch while a submission is shown", () => {
    const hidden = exerciseBlockPostThisStateToIFrameReducer(
      null,
      download({ previous_submission: SUBMISSION as never }),
    )
    const shown = exerciseBlockPostThisStateToIFrameReducer(
      hidden,
      download({
        previous_submission: SUBMISSION as never,
        previous_submission_grading: GRADING as never,
      }),
    )

    expect(shown).toMatchObject([
      { view_type: "view-submission", data: { grading: { score_given: 1 } } },
    ])
  })

  it("gives the iframe nothing new when the refetch after a submit matches its grading", () => {
    const answering = exerciseBlockPostThisStateToIFrameReducer(null, download({}))
    const graded = exerciseBlockPostThisStateToIFrameReducer(answering, {
      type: "submissionGraded",
      payload: {
        exercise_task_submission_results: [
          {
            submission: { ...SUBMISSION, exercise_task_id: "task-1" },
            grading: GRADING,
            model_solution_spec: null,
            exercise_task_exercise_service_slug: "quizzes",
          },
        ],
        user_course_instance_exercise_service_variables: [],
      } as never,
      signedIn: true,
    })

    const refetched = exerciseBlockPostThisStateToIFrameReducer(
      graded,
      download({
        previous_submission: { ...SUBMISSION, exercise_task_id: "task-1" } as never,
        previous_submission_grading: GRADING as never,
        model_solution_spec: null,
      }),
    )

    expect(refetched).toEqual(graded)
  })

  it("returns to answering when a refetch has no submission", () => {
    const viewing = exerciseBlockPostThisStateToIFrameReducer(
      null,
      download({ previous_submission: SUBMISSION as never }),
    )
    const reset = exerciseBlockPostThisStateToIFrameReducer(viewing, download({}))

    expect(reset).toMatchObject([{ view_type: "answer-exercise" }])
  })

  describe("can_create_paste", () => {
    it("is set for a signed-in student's course exercise, answering or viewing", () => {
      const answering = exerciseBlockPostThisStateToIFrameReducer(null, download({}))
      const viewing = exerciseBlockPostThisStateToIFrameReducer(
        null,
        download({ previous_submission: SUBMISSION as never }),
      )
      expect(answering).toMatchObject([{ view_type: "answer-exercise", can_create_paste: true }])
      expect(viewing).toMatchObject([{ view_type: "view-submission", can_create_paste: true }])
    })

    it("is not set for guests, students not enrolled here or exam exercises", () => {
      const guest = exerciseBlockPostThisStateToIFrameReducer(
        null,
        download({}, { signedIn: false }),
      )
      const notEnrolled = exerciseBlockPostThisStateToIFrameReducer(
        null,
        download({}, { isEnrolled: false }),
      )
      const exam = exerciseBlockPostThisStateToIFrameReducer(
        null,
        download({}, { exercise: { course_id: null } }),
      )
      expect(guest).toMatchObject([{ can_create_paste: false }])
      expect(notEnrolled).toMatchObject([{ can_create_paste: false }])
      expect(exam).toMatchObject([{ can_create_paste: false }])
    })

    it("carries over to the graded view of a just sent answer", () => {
      const answering = exerciseBlockPostThisStateToIFrameReducer(null, download({}))
      const graded = exerciseBlockPostThisStateToIFrameReducer(answering, {
        type: "submissionGraded",
        signedIn: true,
        payload: {
          exercise_task_submission_results: [
            {
              submission: { exercise_task_id: "task-1", data_json: null },
              grading: GRADING,
              model_solution_spec: null,
              exercise_task_exercise_service_slug: "quizzes",
            },
          ],
          user_course_instance_exercise_service_variables: [],
        } as never,
      })
      expect(graded).toMatchObject([{ view_type: "view-submission", can_create_paste: true }])
    })
  })
})
