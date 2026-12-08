import type { TFunction } from "i18next"

import type { StudentExerciseSlideSubmission } from "@/generated/course-material-api/types.generated"
import { errorNotificationMessage } from "@/shared-module/common/components/Notifications/notificationHelpers"
import { normalizeErrorForDisplay } from "@/shared-module/common/errors/normalizeErrorForDisplay"
import { includeIf } from "@/shared-module/common/utils/nullability"
import type { ExerciseIframeState } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"

import {
  type CapturedExerciseTaskAnswer,
  capturedAnswerToTaskSubmission,
} from "./exerciseTaskAnswer"

/** What answering an iframe's `create-paste` takes: a new paste of the slide, or a share of the
 * submission on screen. */
export type PasteRequest =
  | { kind: "paste"; body: StudentExerciseSlideSubmission }
  | { kind: "share"; exerciseSlideSubmissionId: string }

/** A link made for a `create-paste`, or why none was. */
export type PasteOutcome =
  | { success: true; url: string; pasteId: string }
  | { success: false; error: string; retryAfterSeconds?: number }

/**
 * Decides how to answer a `create-paste` from the iframe whose state is `requesterState`.
 *
 * A paste covers the whole slide, built the way a submit builds its body, whatever each answer's
 * shape and whether or not it is `valid`. A submission on screen is shared as it is. `null` when the
 * host offered no paste to that iframe, or has no submission to share.
 */
export function pasteRequestFor(
  requesterState: ExerciseIframeState | undefined,
  exerciseSlideId: string,
  slideTaskIds: string[],
  answers: ReadonlyMap<string, CapturedExerciseTaskAnswer>,
  viewedSlideSubmissionId: string | null,
): PasteRequest | null {
  if (requesterState === undefined || !canCreatePaste(requesterState)) {
    return null
  }
  if (requesterState.view_type === "view-submission") {
    return viewedSlideSubmissionId === null
      ? null
      : { kind: "share", exerciseSlideSubmissionId: viewedSlideSubmissionId }
  }
  return {
    kind: "paste",
    body: {
      exercise_slide_id: exerciseSlideId,
      exercise_task_submissions: slideTaskIds.map((taskId) =>
        capturedAnswerToTaskSubmission(taskId, answers.get(taskId)),
      ),
    },
  }
}

/** Whether the iframe in `state` may ask for a paste or remove one it made. */
export function canCreatePaste(state: ExerciseIframeState): boolean {
  return state.view_type !== "exercise-editor" && state.can_create_paste === true
}

/** A failed paste or share as the iframe shows it: in the student's language, never the server's
 * raw English, with how long to wait when waiting helps. */
export function pasteFailure(error: unknown, t: TFunction<"errors">): PasteOutcome {
  const retryAfterSeconds = normalizeErrorForDisplay(error, t).retryAfterSeconds
  return {
    success: false,
    error: errorNotificationMessage(error, t),
    ...includeIf(retryAfterSeconds !== null, { retryAfterSeconds }),
  }
}
