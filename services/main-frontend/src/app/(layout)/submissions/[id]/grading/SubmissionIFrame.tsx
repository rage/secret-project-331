"use client"

import React, { useCallback, useContext, useMemo } from "react"
import { useTranslation } from "react-i18next"

import LtiToolSubmission from "@/components/lti/exercise/LtiToolSubmission"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import type { CourseMaterialExerciseTask } from "@/generated/api/types.generated"
import type { StudentExerciseTaskSubmissionResult } from "@/generated/course-material-api/types.generated"
import {
  ThrottledChildRenderer,
  type ChildFactoryWithCallback,
} from "@/shared-module/common/components/ThrottledChildRenderer"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { useReportExerciseIframeFailure } from "@/shared-module/common/hooks/useReportExerciseIframeFailure"
import getGuestPseudonymousUserId from "@/shared-module/common/utils/getGuestPseudonymousUserId"
import { LTI_TOOL_EXERCISE_TYPE } from "@/shared-module/common/utils/ltiExercise"
import {
  exerciseTaskGradingToExerciseTaskGradingResult,
  storedAnswerToViewSubmissionFields,
} from "@/shared-module/common/utils/typeMappter"
import { useDialog, ErrorNotice } from "@/shared-module/components"
import MessageChannelIFrame from "@/shared-module/exercise-iframe-host/MessageChannelIFrame"
import { EXERCISE_IFRAME_QUEUE_ID } from "@/stores/course-material/throttledRendererStore"

const VIEW_SUBMISSION = "view-submission" as const
const TITLE = "VIEW SUBMISSION"

interface SubmissionIFrameProps {
  coursematerialExerciseTask: CourseMaterialExerciseTask
  throttled?: boolean
  /** `false` for an ungraded answer snapshot, which has no grading to show. */
  isGraded?: boolean
  /** Accessible name of the frame, e.g. "Answer by <student>". */
  title?: string
}

interface SubmissionState {
  submission_result: StudentExerciseTaskSubmissionResult
  answer_fields: ReturnType<typeof storedAnswerToViewSubmissionFields>
  public_spec: unknown
}

const SubmissionIFrame: React.FC<React.PropsWithChildren<SubmissionIFrameProps>> = ({
  coursematerialExerciseTask,
  throttled = false,
  isGraded = true,
  title = TITLE,
}) => {
  const loginStateContext = useContext(LoginStateContext)
  const { t } = useTranslation()
  const dialog = useDialog()
  const isLtiTool = coursematerialExerciseTask.exercise_service_slug === LTI_TOOL_EXERCISE_TYPE
  const lti = useLtiEnabled({ isNeeded: isLtiTool })
  const handleMessageFromIframe = useCallback(
    (messageContainer: unknown, _responsePort: MessagePort) => {
      console.info(messageContainer)
    },
    [],
  )

  const missingUrl =
    !coursematerialExerciseTask.exercise_iframe_url ||
    coursematerialExerciseTask.exercise_iframe_url.trim() === ""
  const missingGrading = isGraded && !coursematerialExerciseTask.previous_submission_grading
  const previousSubmission = coursematerialExerciseTask.previous_submission
  const missingSubmission = previousSubmission === null || previousSubmission === undefined

  const readyForIframe = !missingUrl && !missingGrading && !missingSubmission

  const state = useMemo((): SubmissionState | null => {
    if (!readyForIframe || !previousSubmission) {
      return null
    }
    return {
      public_spec: coursematerialExerciseTask.public_spec,
      submission_result: {
        submission: previousSubmission,
        grading: coursematerialExerciseTask.previous_submission_grading ?? null,
        model_solution_spec: coursematerialExerciseTask.model_solution_spec,
        exercise_task_exercise_service_slug: coursematerialExerciseTask.exercise_service_slug,
      },
      answer_fields: storedAnswerToViewSubmissionFields(previousSubmission),
    }
  }, [readyForIframe, previousSubmission, coursematerialExerciseTask])

  const postThisStateToIFrame = useMemo(() => {
    if (!state || !previousSubmission) {
      return null
    }
    return {
      view_type: VIEW_SUBMISSION,
      exercise_task_id: previousSubmission.exercise_task_id,
      user_information: {
        pseudonymous_id:
          coursematerialExerciseTask.pseudonumous_user_id ?? getGuestPseudonymousUserId(),
        signed_in: Boolean(loginStateContext.signedIn),
      },
      data: {
        public_spec: state.public_spec,
        ...state.answer_fields,
        model_solution_spec: state.submission_result.model_solution_spec,
        grading: exerciseTaskGradingToExerciseTaskGradingResult(state.submission_result.grading),
      },
    }
  }, [state, previousSubmission, coursematerialExerciseTask, loginStateContext.signedIn])

  const url = `${coursematerialExerciseTask.exercise_iframe_url ?? ""}`
  const failureReportHandlers = useReportExerciseIframeFailure({
    url,
    exerciseServiceSlug: coursematerialExerciseTask.exercise_service_slug,
    viewType: VIEW_SUBMISSION,
    exerciseTaskId: coursematerialExerciseTask.id,
  })

  const throttledChildFactory = useCallback<ChildFactoryWithCallback>(
    (onReady) => (
      <MessageChannelIFrame
        dialog={dialog}
        url={url}
        onMessageFromIframe={handleMessageFromIframe}
        postThisStateToIFrame={postThisStateToIFrame}
        title={title}
        onReady={onReady}
        {...failureReportHandlers}
      />
    ),
    [url, handleMessageFromIframe, postThisStateToIFrame, dialog, title, failureReportHandlers],
  )

  if (isLtiTool && lti.isLoading) {
    return null
  }
  if (isLtiTool && lti.isEnabled) {
    return <LtiToolSubmission grading={coursematerialExerciseTask.previous_submission_grading} />
  }
  if (missingUrl) {
    return <ErrorNotice error={t("error-cannot-render-exercise-task-missing-url")} />
  }
  if (missingGrading) {
    return <ErrorNotice error={t("error-cannot-render-exercise-task-missing-url")} />
  }
  if (missingSubmission) {
    return <ErrorNotice error={t("error-cannot-render-exercise-task-missing-submission")} />
  }

  if (!state || !postThisStateToIFrame) {
    return null
  }

  if (throttled) {
    return (
      <ThrottledChildRenderer
        qid={EXERCISE_IFRAME_QUEUE_ID}
        id={`submission-iframe-${coursematerialExerciseTask.id}`}
      >
        {throttledChildFactory}
      </ThrottledChildRenderer>
    )
  }

  return (
    <MessageChannelIFrame
      dialog={dialog}
      url={url}
      onMessageFromIframe={handleMessageFromIframe}
      postThisStateToIFrame={postThisStateToIFrame}
      title={title}
      {...failureReportHandlers}
    />
  )
}

export default SubmissionIFrame
