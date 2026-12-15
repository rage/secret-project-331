"use client"

import { useAtomValue } from "jotai"
import React, { useCallback, useEffect, useImperativeHandle, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import {
  ThrottledChildRenderer,
  type ChildFactoryWithCallback,
} from "@/shared-module/common/components/ThrottledChildRenderer"
import { useReportExerciseIframeFailure } from "@/shared-module/common/hooks/useReportExerciseIframeFailure"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { useDialog, ErrorNotice } from "@/shared-module/components"
import MessageChannelIFrame, {
  type IframeConnectionState,
  type MessageChannelIFrameHandle,
} from "@/shared-module/exercise-iframe-host/MessageChannelIFrame"
import type {
  ExerciseIframeState,
  MessageToIframe,
} from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import { isMessageFromIframe } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types.guard"
import { courseMaterialAtom } from "@/state/course-material"
import { EXERCISE_IFRAME_QUEUE_ID } from "@/stores/course-material/throttledRendererStore"
import { AnswerPreparations } from "@/utils/course-material/answerPreparation"
import { type AnswerProofSolver, uploadWithAnswerProof } from "@/utils/course-material/answerProof"
import { canCreatePaste, type PasteOutcome } from "@/utils/course-material/exercisePaste"
import type { CapturedExerciseTaskAnswer } from "@/utils/course-material/exerciseTaskAnswer"
import { uploadFilesForExerciseTaskAnswer } from "@/utils/uploadFilesFromExerciseIframe"

interface ExerciseTaskIframeProps {
  exerciseTaskId: string
  exerciseServiceSlug: string
  url: string
  postThisStateToIFrame: ExerciseIframeState | null
  setAnswer: ((answer: CapturedExerciseTaskAnswer) => void) | null
  title: string
  headingBeforeIframe?: string
  /** Names the files the iframe asks to download; see `MessageChannelIFrame`. */
  overrideDownloadFilename?: (url: string) => string
  /** See `MessageChannelIFrame`; enable only for views whose iframe always sends `ready`. */
  detectLoadFailure?: boolean
  onConnectionStateChange?: (state: IframeConnectionState) => void
  /** Uploads with `?for=snapshot`, for an answer that can no longer be submitted, only pasted. */
  uploadForSnapshot?: boolean
  /** Supplies the proof uploads send; the answer naming the files must send the same one. */
  answerProof?: AnswerProofSolver
  /** Answers `create-paste`; absent when the host offers no paste here. */
  onCreatePaste?: () => Promise<PasteOutcome>
  /** Answers `remove-paste`, resolving with the error to show or `null` on success. */
  onRemovePaste?: (pasteId: string) => Promise<string | null>
  ref?: React.Ref<ExerciseTaskIframeHandle>
}

/** Imperative API of `ExerciseTaskIframe`, passed through its `ref` prop. */
export interface ExerciseTaskIframeHandle {
  /** See `MessageChannelIFrameHandle.focusFirstInvalid`. */
  focusFirstInvalid: () => void
  /**
   * Asks the iframe to make its answer ready to store and resolves with that answer: the last one
   * it reported before replying, which later edits do not replace; see `PrepareAnswerMessage`.
   * Joins a request already running. Rejects with the reason to show when the iframe fails,
   * reloads, is not connected or does not answer in time.
   */
  prepareAnswer: () => Promise<CapturedExerciseTaskAnswer | null>
}

/**
 * Upload files on the iframe's behalf (plugins never store data themselves) and return the stored
 * ordered host-assigned id/URL entries. A logged-in student is authorized to upload files bound to
 * their own exercise task.
 */
const ExerciseTaskIframe: React.FC<React.PropsWithChildren<ExerciseTaskIframeProps>> = ({
  exerciseTaskId,
  exerciseServiceSlug,
  url,
  postThisStateToIFrame,
  setAnswer,
  title,
  headingBeforeIframe,
  overrideDownloadFilename,
  detectLoadFailure,
  onConnectionStateChange,
  uploadForSnapshot = false,
  answerProof,
  onCreatePaste,
  onRemovePaste,
  ref,
}) => {
  const { t } = useTranslation()
  const dialog = useDialog()
  const channelRef = useRef<MessageChannelIFrameHandle>(null)
  const [preparations] = useState(() => new AnswerPreparations())
  const notPreparedMessageRef = useRef("")
  useEffect(() => {
    notPreparedMessageRef.current = t("exercise-answer-not-prepared")
  }, [t])
  // Only on unmount: the iframe can no longer reply, so a pending submit must not wait it out.
  useEffect(() => () => preparations.fail(new Error(notPreparedMessageRef.current)), [preparations])
  const lastAnswerRef = useRef<CapturedExerciseTaskAnswer | null>(null)
  const preparedAnswerRef = useRef<CapturedExerciseTaskAnswer | null>(null)
  useImperativeHandle(
    ref,
    () => ({
      focusFirstInvalid: () => channelRef.current?.focusFirstInvalid(),
      prepareAnswer: async () => {
        const notPrepared = t("exercise-answer-not-prepared")
        await preparations.prepare(
          (requestId) => {
            // oxlint-disable-next-line i18next/no-literal-string
            const message: MessageToIframe = { message: "prepare-answer", requestId }
            return channelRef.current?.postMessage(message) ?? false
          },
          () => new Error(notPrepared),
        )
        return preparedAnswerRef.current
      },
    }),
    [preparations, t],
  )
  const lastAnswerDataRef = useRef<unknown>(undefined)
  const getAnswerDraft = useCallback(() => lastAnswerDataRef.current, [])
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const failureReportHandlers = useReportExerciseIframeFailure({
    url,
    exerciseServiceSlug,
    viewType: postThisStateToIFrame?.view_type,
    courseId: courseMaterialState.course?.id,
    examId: courseMaterialState.examData?.id,
    pageId: courseMaterialState.page?.id,
    exerciseTaskId,
  })

  const offersPaste = postThisStateToIFrame !== null && canCreatePaste(postThisStateToIFrame)

  const handleMessageFromIframe = useCallback(
    async (messageContainer: unknown, responsePort: MessagePort) => {
      if (!isMessageFromIframe(messageContainer)) {
        return
      }

      if (messageContainer.message === "current-state") {
        const { data, valid, files, validityMessages, submittedElsewhere } = messageContainer
        lastAnswerDataRef.current = data
        const answer: CapturedExerciseTaskAnswer = {
          data,
          valid,
          ...omitUndefined({ files, validityMessages, submittedElsewhere }),
        }
        lastAnswerRef.current = answer
        setAnswer?.(answer)
      } else if (messageContainer.message === "answer-prepared") {
        preparedAnswerRef.current = lastAnswerRef.current
        preparations.settle(
          messageContainer.requestId,
          messageContainer.success ? null : new Error(messageContainer.error),
        )
      } else if (messageContainer.message === "file-upload") {
        let response: MessageToIframe
        if (
          postThisStateToIFrame?.view_type === "answer-exercise" &&
          !preparations.takeUploadAllowance()
        ) {
          response = {
            // oxlint-disable-next-line i18next/no-literal-string
            message: "upload-result",
            requestId: messageContainer.requestId,
            success: false,
            // oxlint-disable-next-line i18next/no-literal-string
            error: "An answer may upload files only while preparing it, once per prepare-answer",
          }
          // oxlint-disable-next-line unicorn/require-post-message-target-origin -- MessagePort.postMessage takes no targetOrigin
          responsePort.postMessage(response)
          return
        }
        try {
          const files = await uploadWithAnswerProof(answerProof, (proof) =>
            uploadFilesForExerciseTaskAnswer(
              exerciseTaskId,
              messageContainer.files,
              uploadForSnapshot,
              proof,
            ),
          )
          response = {
            // oxlint-disable-next-line i18next/no-literal-string
            message: "upload-result",
            requestId: messageContainer.requestId,
            success: true,
            files,
          }
        } catch (e) {
          response = {
            // oxlint-disable-next-line i18next/no-literal-string
            message: "upload-result",
            requestId: messageContainer.requestId,
            success: false,
            error: e instanceof Error ? e.message : String(e),
          }
        }
        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- MessagePort.postMessage takes no targetOrigin
        responsePort.postMessage(response)
      } else if (messageContainer.message === "create-paste") {
        // oxlint-disable-next-line i18next/no-literal-string
        const envelope = { message: "paste-result", requestId: messageContainer.requestId } as const
        const outcome: PasteOutcome =
          onCreatePaste && offersPaste
            ? await onCreatePaste()
            : { success: false, error: t("paste-not-available") }
        const response: MessageToIframe = { ...envelope, ...outcome }
        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- MessagePort.postMessage takes no targetOrigin
        responsePort.postMessage(response)
      } else if (messageContainer.message === "remove-paste") {
        const envelope = {
          // oxlint-disable-next-line i18next/no-literal-string
          message: "remove-paste-result",
          requestId: messageContainer.requestId,
        } as const
        const error =
          onRemovePaste && offersPaste
            ? await onRemovePaste(messageContainer.pasteId)
            : t("paste-not-available")
        const response: MessageToIframe =
          error === null ? { ...envelope, success: true } : { ...envelope, success: false, error }
        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- MessagePort.postMessage takes no targetOrigin
        responsePort.postMessage(response)
      }
    },
    [
      setAnswer,
      exerciseTaskId,
      uploadForSnapshot,
      answerProof,
      onCreatePaste,
      onRemovePaste,
      offersPaste,
      postThisStateToIFrame?.view_type,
      preparations,
      t,
    ],
  )

  const childFactory = useCallback<ChildFactoryWithCallback>(
    (onReady: () => void) => {
      return (
        <MessageChannelIFrame
          dialog={dialog}
          {...omitUndefined({
            headingBeforeIframe,
            overrideDownloadFilename,
            detectLoadFailure,
          })}
          ref={channelRef}
          url={url}
          postThisStateToIFrame={postThisStateToIFrame}
          onMessageFromIframe={handleMessageFromIframe}
          onReady={onReady}
          onConnectionStateChange={(state) => {
            // A reloaded iframe never saw the request, so it would only time out.
            if (state.status !== "connected") {
              preparations.fail(new Error(t("exercise-answer-not-prepared")))
            }
            failureReportHandlers.onConnectionStateChange(state)
            onConnectionStateChange?.(state)
          }}
          getAnswerDraft={getAnswerDraft}
          title={title}
          onReloadRequested={failureReportHandlers.onReloadRequested}
        />
      )
    },
    [
      url,
      postThisStateToIFrame,
      handleMessageFromIframe,
      headingBeforeIframe,
      title,
      dialog,
      overrideDownloadFilename,
      detectLoadFailure,
      onConnectionStateChange,
      getAnswerDraft,
      failureReportHandlers,
      preparations,
      t,
    ],
  )

  if (!url || url.trim() === "") {
    return <ErrorNotice error={t("cannot-render-exercise-task-missing-url")} />
  }

  return (
    <ThrottledChildRenderer
      qid={EXERCISE_IFRAME_QUEUE_ID}
      id={`exercise-iframe-${String(exerciseTaskId)}`}
    >
      {childFactory}
    </ThrottledChildRenderer>
  )
}

export default ExerciseTaskIframe
