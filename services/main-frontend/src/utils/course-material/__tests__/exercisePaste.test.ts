import { omitUndefined } from "@/shared-module/common/utils/nullability"
import type { ExerciseIframeState } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

import { pasteRequestFor } from "../exercisePaste"

const USER = { pseudonymous_id: "p", signed_in: true }

const answering = (can_create_paste?: boolean): ExerciseIframeState => ({
  view_type: "answer-exercise",
  exercise_task_id: "task-1",
  user_information: USER,
  ...omitUndefined({ can_create_paste }),
  data: { public_spec: null, previous_submission: null },
})

const viewing: ExerciseIframeState = {
  view_type: "view-submission",
  exercise_task_id: "task-1",
  user_information: USER,
  can_create_paste: true,
  data: { grading: null, user_answer: null, public_spec: null, model_solution_spec: null },
}

const editing: ExerciseIframeState = {
  view_type: "exercise-editor",
  exercise_task_id: "task-1",
  user_information: USER,
  data: { private_spec: null },
}

describe("pasteRequestFor", () => {
  it("pastes every task of the slide, an unanswered one as empty JSON", () => {
    const answers = new Map([["task-1", { valid: false, data: { code: "x" } }]])
    expect(
      pasteRequestFor(answering(true), "slide-1", ["task-1", "task-2"], answers, null),
    ).toEqual({
      kind: "paste",
      body: {
        exercise_slide_id: "slide-1",
        exercise_task_submissions: [
          { exercise_task_id: "task-1", answer_kind: "json", data_json: { code: "x" } },
          { exercise_task_id: "task-2", answer_kind: "json", data_json: null },
        ],
      },
    })
  })

  it("shares a submission on screen", () => {
    expect(pasteRequestFor(viewing, "slide-1", ["task-1"], new Map(), "submission-1")).toEqual({
      kind: "share",
      exerciseSlideSubmissionId: "submission-1",
    })
    expect(pasteRequestFor(viewing, "slide-1", ["task-1"], new Map(), null)).toBeNull()
  })

  it.each([
    ["no state", undefined],
    ["a state that offers no paste", answering()],
    ["a state that says no", answering(false)],
    ["the exercise editor", editing],
  ])("answers nothing for %s", (_, state) => {
    expect(pasteRequestFor(state, "slide-1", ["task-1"], new Map(), "submission-1")).toBeNull()
  })
})
