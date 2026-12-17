"use client"

import { css } from "@emotion/css"
import type { UseQueryResult } from "@tanstack/react-query"
import { useEffect, useImperativeHandle, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { useDialog } from "@/shared-module/components"
import MessageChannelIFrame, {
  type MessageChannelIFrameHandle,
} from "@/shared-module/exercise-iframe-host/MessageChannelIFrame"
import type {
  CurrentStateMessage,
  ExerciseIframeState,
  FileUploadResultEntry,
  MessageToIframe,
  UserInformation,
} from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import { isMessageFromIframe } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types.guard"
import { AnswerPreparations } from "@/utils/course-material/answerPreparation"
import { uploadFilesFromExerciseServiceIframe } from "@/utils/uploadFilesFromExerciseIframe"

interface PlaygroundExerciseIframeProps {
  url: string
  publicSpecQuery: UseQueryResult<unknown, unknown>
  userAnswer: unknown
  setCurrentStateReceivedFromIframe: React.Dispatch<
    React.SetStateAction<CurrentStateMessage | null>
  >
  showIframeBorders: boolean
  disableSandbox: boolean
  userInformation: UserInformation
  /** Both lists are in request order, so the host can pair each result with the file it came from. */
  onFilesUploaded: (files: readonly File[], entries: FileUploadResultEntry[]) => void
  /** Not `ref`: `withErrorBoundary` would take that one. */
  handleRef?: React.Ref<PlaygroundExerciseIframeHandle>
}

/** Imperative API of `PlaygroundExerciseIframe`, passed through its `ref` prop. */
export interface PlaygroundExerciseIframeHandle {
  /**
   * Asks the iframe to prepare its answer, as the course material does before a submit, and
   * resolves with the last `current-state` it posted before replying. Rejects when the iframe
   * fails, reloads or does not reply.
   */
  prepareAnswer: () => Promise<CurrentStateMessage | null>
}

const UPLOAD_OUTSIDE_PREPARE =
  "An answer may upload files only while preparing it, once per prepare-answer"

const notPrepared = () => new Error("The exercise did not prepare its answer")

const EXAMPLE_UUID = "886d57ba-4c88-4d88-9057-5e88f35ae25f"
const TITLE = "PLAYGROUND"

const PlaygroundExerciseIframe: React.FC<
  React.PropsWithChildren<PlaygroundExerciseIframeProps>
> = ({
  url,
  publicSpecQuery,
  setCurrentStateReceivedFromIframe,
  showIframeBorders,
  disableSandbox,
  userInformation,
  userAnswer,
  onFilesUploaded,
  handleRef,
}) => {
  const { t } = useTranslation()
  const dialog = useDialog()
  const channelRef = useRef<MessageChannelIFrameHandle>(null)
  const latestStateRef = useRef<CurrentStateMessage | null>(null)
  const preparedStateRef = useRef<CurrentStateMessage | null>(null)
  const [preparations] = useState(() => new AnswerPreparations())
  useEffect(() => () => preparations.fail(notPrepared()), [preparations])
  useImperativeHandle(
    handleRef,
    () => ({
      prepareAnswer: async () => {
        await preparations.prepare((requestId) => {
          // oxlint-disable-next-line i18next/no-literal-string
          const message: MessageToIframe = { message: "prepare-answer", requestId }
          return channelRef.current?.postMessage(message) ?? false
        }, notPrepared)
        return preparedStateRef.current
      },
    }),
    [preparations],
  )
  if (publicSpecQuery.isLoading || publicSpecQuery.isError) {
    return <div>{t("error-no-public-spec")}</div>
  }
  // Makes sure the iframe renders again when the data changes
  const iframeKey =
    url +
    JSON.stringify(publicSpecQuery.data) +
    disableSandbox +
    JSON.stringify(userAnswer) +
    JSON.stringify(userInformation)
  return (
    <div
      className={css`
        margin-top: 1rem;
      `}
    >
      <MessageChannelIFrame
        ref={channelRef}
        dialog={dialog}
        key={iframeKey}
        url={url}
        onConnectionStateChange={(state) => {
          // A new document never saw the request, and has reported no answer yet.
          if (state.status !== "connected") {
            latestStateRef.current = null
            preparations.fail(notPrepared())
          }
        }}
        postThisStateToIFrame={
          {
            // oxlint-disable-next-line i18next/no-literal-string
            view_type: "answer-exercise",
            exercise_task_id: EXAMPLE_UUID,
            user_information: userInformation,
            data: {
              public_spec: publicSpecQuery.data,
              previous_submission: userAnswer,
            },
          } as ExerciseIframeState
        }
        onMessageFromIframe={async (msg, responsePort) => {
          if (isMessageFromIframe(msg)) {
            if (msg.message === "current-state") {
              latestStateRef.current = msg
              setCurrentStateReceivedFromIframe(msg)
            } else if (msg.message === "answer-prepared") {
              preparedStateRef.current = latestStateRef.current
              preparations.settle(msg.requestId, msg.success ? null : new Error(msg.error))
            } else if (msg.message === "file-upload") {
              let response: MessageToIframe
              if (!preparations.takeUploadAllowance()) {
                // Refused like the course material does, so a service author finds out here.
                response = {
                  // oxlint-disable-next-line i18next/no-literal-string
                  message: "upload-result",
                  requestId: msg.requestId,
                  success: false,
                  error: UPLOAD_OUTSIDE_PREPARE,
                }
                // oxlint-disable-next-line unicorn/require-post-message-target-origin -- postMessage 2nd arg is transferables, not targetOrigin
                responsePort.postMessage(response)
                return
              }
              try {
                const files = await uploadFilesFromExerciseServiceIframe("playground", msg.files)
                onFilesUploaded(msg.files, files)
                response = {
                  // oxlint-disable-next-line i18next/no-literal-string
                  message: "upload-result",
                  requestId: msg.requestId,
                  success: true,
                  files,
                }
              } catch (e) {
                response = {
                  // oxlint-disable-next-line i18next/no-literal-string
                  message: "upload-result",
                  requestId: msg.requestId,
                  success: false,
                  error: e instanceof Error ? e.message : String(e),
                }
              }
              // oxlint-disable-next-line unicorn/require-post-message-target-origin -- postMessage 2nd arg is transferables, not targetOrigin
              responsePort.postMessage(response)
            }
          }
        }}
        title={TITLE}
        showBorders={showIframeBorders}
        disableSandbox={disableSandbox}
      />
    </div>
  )
}

/**
 * The answer to grade: the iframe's latest, prepared first when the service declares
 * `prepares_answers`. Throws when the iframe has reported no answer.
 */
export async function playgroundAnswerToGrade(
  iframe: PlaygroundExerciseIframeHandle | null,
  preparesAnswers: boolean,
  latest: CurrentStateMessage | null,
): Promise<CurrentStateMessage> {
  const state = preparesAnswers ? ((await iframe?.prepareAnswer()) ?? null) : latest
  if (!state) {
    throw new Error("No current state received from the iframe")
  }
  return state
}

export default withErrorBoundary(PlaygroundExerciseIframe)
