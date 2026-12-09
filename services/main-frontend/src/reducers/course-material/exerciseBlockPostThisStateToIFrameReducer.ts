import type {
  CourseMaterialExercise,
  StudentExerciseSlideSubmissionResult,
  UserCourseExerciseServiceVariable,
} from "@/generated/course-material-api/types.generated"
import getGuestPseudonymousUserId from "@/shared-module/common/utils/getGuestPseudonymousUserId"
import {
  storedAnswerToAnswerExerciseFields,
  storedAnswerToViewSubmissionFields,
  exerciseTaskGradingToExerciseTaskGradingResult,
} from "@/shared-module/common/utils/typeMappter"
import type {
  ExerciseIframeState,
  UserVariablesMap,
} from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

export interface ExerciseDownloadedAction {
  type: "exerciseDownloaded"
  payload: CourseMaterialExercise
  signedIn: boolean
  /** Enrolled on this language version of the course, which a paste needs. */
  isEnrolled: boolean
  isChapterLocked: boolean
}

export interface SubmissionGradedAction {
  type: "submissionGraded"
  payload: StudentExerciseSlideSubmissionResult
  signedIn: boolean
}

export interface TryAgain {
  type: "tryAgain"
  payload: CourseMaterialExercise
  signedIn: boolean
  /** See `ExerciseDownloadedAction`. */
  isEnrolled: boolean
  isChapterLocked: boolean
}

export type PostThisStateToIFrameAction =
  | ExerciseDownloadedAction
  | SubmissionGradedAction
  | TryAgain

function userVariableListToMap(list: UserCourseExerciseServiceVariable[]): UserVariablesMap {
  const res: UserVariablesMap = {}
  list.forEach((item) => (res[item.variable_key] = item.variable_value))
  return res
}

/** Pastes are the student's own, so they need an account, an enrollment and a course exercise
 * (not an exam's). */
function canCreatePaste(
  action: ExerciseDownloadedAction | TryAgain,
  exercise: { course_id?: string | null },
): boolean {
  return (
    action.signedIn &&
    action.isEnrolled &&
    exercise.course_id !== null &&
    exercise.course_id !== undefined
  )
}

export default function exerciseBlockPostThisStateToIFrameReducer(
  prev: ExerciseIframeState[] | null,
  action: PostThisStateToIFrameAction,
): ExerciseIframeState[] | null {
  switch (action.type) {
    case "exerciseDownloaded": {
      const exerciseTasks = action.payload.current_exercise_slide.exercise_tasks
      const can_create_paste = canCreatePaste(action, action.payload.exercise)
      return exerciseTasks
        .toSorted((a, b) => a.order_number - b.order_number)
        .map<ExerciseIframeState>((exerciseTask) => {
          const userVariables = userVariableListToMap(
            action.payload.user_course_instance_exercise_service_variables.filter(
              (variable) => variable.exercise_service_slug === exerciseTask.exercise_service_slug,
            ),
          )
          if (action.isChapterLocked && exerciseTask.previous_submission) {
            return {
              view_type: "view-submission",
              exercise_task_id: exerciseTask.id,
              user_information: {
                pseudonymous_id: exerciseTask.pseudonumous_user_id ?? getGuestPseudonymousUserId(),
                signed_in: action.signedIn,
              },
              user_variables: userVariables,
              can_create_paste,
              data: {
                public_spec: exerciseTask.public_spec,
                model_solution_spec: exerciseTask.model_solution_spec,
                grading: exerciseTaskGradingToExerciseTaskGradingResult(
                  exerciseTask.previous_submission_grading,
                ),
                ...storedAnswerToViewSubmissionFields(exerciseTask.previous_submission),
              },
            }
          } else if (exerciseTask.previous_submission) {
            return {
              view_type: "view-submission",
              exercise_task_id: exerciseTask.id,
              user_information: {
                pseudonymous_id: exerciseTask.pseudonumous_user_id ?? getGuestPseudonymousUserId(),
                signed_in: action.signedIn,
              },
              user_variables: userVariables,
              can_create_paste,
              data: {
                public_spec: exerciseTask.public_spec,
                model_solution_spec: exerciseTask.model_solution_spec,
                grading: exerciseTaskGradingToExerciseTaskGradingResult(
                  exerciseTask.previous_submission_grading,
                ),
                ...storedAnswerToViewSubmissionFields(exerciseTask.previous_submission),
              },
            }
          }
          return {
            view_type: "answer-exercise",
            exercise_task_id: exerciseTask.id,
            user_information: {
              pseudonymous_id: exerciseTask.pseudonumous_user_id ?? getGuestPseudonymousUserId(),
              signed_in: action.signedIn,
            },
            user_variables: userVariables,
            can_create_paste,
            data: {
              public_spec: exerciseTask.public_spec,
              // Checked that this does not exist in the else if above.
              previous_submission: null,
            },
          }
        })
    }
    case "submissionGraded": {
      return action.payload.exercise_task_submission_results.map((submissionResult) => {
        const prevTask = prev?.find(
          (x) => x.exercise_task_id === submissionResult.submission.exercise_task_id,
        )
        const userVariables = userVariableListToMap(
          action.payload.user_course_instance_exercise_service_variables.filter(
            (variable) =>
              variable.exercise_service_slug ===
              submissionResult.exercise_task_exercise_service_slug,
          ),
        )
        const public_spec =
          !prevTask || prevTask.view_type === "exercise-editor" ? null : prevTask.data.public_spec
        return {
          view_type: "view-submission",
          exercise_task_id: submissionResult.submission.exercise_task_id,
          user_information: {
            pseudonymous_id:
              prevTask?.user_information.pseudonymous_id ?? getGuestPseudonymousUserId(), // Should we use the getGuestPseudonymousUserId() function here? I think the case where we would not find the previous task does not happen in practice.
            signed_in: action.signedIn,
          },
          user_variables: userVariables,
          can_create_paste:
            prevTask?.view_type === "exercise-editor"
              ? false
              : (prevTask?.can_create_paste ?? false),
          data: {
            grading: exerciseTaskGradingToExerciseTaskGradingResult(submissionResult.grading),
            model_solution_spec: submissionResult.model_solution_spec,
            public_spec,
            ...storedAnswerToViewSubmissionFields(submissionResult.submission),
          },
        }
      })
    }
    case "tryAgain": {
      const exerciseTasks = action.payload.current_exercise_slide.exercise_tasks
      const can_create_paste = canCreatePaste(action, action.payload.exercise)

      return exerciseTasks.map((exerciseTask) => {
        const userVariables = userVariableListToMap(
          action.payload.user_course_instance_exercise_service_variables.filter(
            (variable) => variable.exercise_service_slug === exerciseTask.exercise_service_slug,
          ),
        )
        return {
          view_type: "answer-exercise",
          exercise_task_id: exerciseTask.id,
          user_information: {
            pseudonymous_id: exerciseTask.pseudonumous_user_id ?? getGuestPseudonymousUserId(),
            signed_in: action.signedIn,
          },
          user_variables: userVariables,
          can_create_paste,
          data: {
            public_spec: exerciseTask.public_spec,
            ...storedAnswerToAnswerExerciseFields(exerciseTask.previous_submission),
          },
        }
      })
    }
  }
}
