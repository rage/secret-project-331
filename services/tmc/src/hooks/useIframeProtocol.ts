import { changeLanguage, t as translateGlobally } from "i18next"
import { cloneDeep, isEqual } from "lodash"
import { orderBy } from "natural-orderby"
import { useEffect, useRef, useState } from "react"
import ReactDOM from "react-dom"
import { v4 } from "uuid"

import { requestAnswerFileDownload } from "@/shared-module/exercise-client/client/parentLinks"
import type {
  AnswerPreparedMessage,
  CreatePasteMessage,
  PasteResultMessage,
  RemovePasteMessage,
  RemovePasteResultMessage,
  UploadResultMessage,
} from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import { isMessageToIframe } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types.guard"
import useExerciseServiceParentConnection from "@/shared-module/exercise-react/react/hooks/useExerciseServiceParentConnection"
import useParentDialog from "@/shared-module/exercise-react/react/hooks/useParentDialog"
import { fetchStudentFiles, initialEditorFiles } from "@/util/answerArchive"
import { packAnswerArchive } from "@/util/canonicalArchive"
import type { ExerciseTaskSubmission } from "@/util/exerciseServiceApi"
import {
  clearDraft,
  draftBasis,
  draftKey,
  loadDraft,
  pruneDrafts,
  saveDraft,
} from "@/util/localDraft"
import { PasteError, type PasteLink } from "@/util/paste"
import { type SendBlockerKey, sendBlocker } from "@/util/sendBlocker"
import type { BrowserTestOutcome } from "@/util/sendGate"
import type {
  AnswerActivity,
  ArchiveFiles,
  ExerciseFile,
  ExerciseIframeState,
  MessageToParent,
  ModelSolutionSpec,
  PrivateSpec,
  PublicSpec,
} from "@/util/stateInterfaces"

type PasteReply = PasteResultMessage | RemovePasteResultMessage

type PendingPasteRequest = (reply: PasteReply | null) => void

/** Archive prefix for a spec that names none; consumers ignore the prefix. */
const FALLBACK_ARCHIVE_PREFIX = "exercise"

/**
 * Which archive read failed: the answer the editor starts from, which leaves the answer
 * unsubmittable until a retry succeeds, or the revealed model solution.
 */
export type AnswerArchiveError = "load" | "model-solution"

/** Translates a reason the answer cannot be sent yet; the parent shows it as is. */
export type TranslateBlocker = (key: SendBlockerKey) => string

const translateBlocker: TranslateBlocker = (key) => translateGlobally(key)

/**
 * The current state of the iframe as the parent needs it: the answer's archive, or nothing yet.
 *
 * An answer names its archive in `files`, once there is one, and carries no data of its own. The
 * archive is packed and uploaded only when the parent asks to prepare the answer for sending. The
 * answer is invalid, with the reason in `validityMessages`, until its browser tests allow sending
 * (see `sendBlocker`). An answer from Visual Studio Code is sent by the extension, never from
 * here, so it is always invalid. Null means this view has no current state to report.
 */
export function currentStateMessage(
  state: ExerciseIframeState | null,
  t: TranslateBlocker,
  archiveError: AnswerArchiveError | null = null,
): MessageToParent | null {
  if (state?.view_type === "exercise-editor") {
    // An empty declaration on every message, not an omitted one: this service declares its spec
    // files, and a private spec that names none must say so rather than stay silent.
    return state.private_spec === null
      ? null
      : {
          message: "current-state",
          data: { private_spec: state.private_spec },
          private_spec_files: [],
          ...(state.picked_repository_exercise_id === undefined
            ? {}
            : { repository_exercise_id: state.picked_repository_exercise_id }),
          valid: true,
        }
  }
  if (state === null || state.view_type === "answer-exercise") {
    // A load that failed before there was an answer still owes the parent a reason, or it would
    // ask the student to answer an exercise that is not on screen.
    if (state === null && archiveError !== "load") {
      return null
    }
    const blocker = sendBlocker(state, archiveError)
    const isEditorAnswer = state?.public_spec.type === "editor"
    const archiveId = state === null || isEditorAnswer ? null : state.uploaded_archive_id
    return {
      message: "current-state",
      data: null,
      ...(archiveId === null ? {} : { files: [archiveId] }),
      valid: !isEditorAnswer && blocker === null,
      ...(blocker === null ? {} : { validityMessages: [t(blocker)] }),
      ...(isEditorAnswer ? { submittedElsewhere: true } : {}),
    }
  }
  return null
}

function requestRepoExercises(port: MessagePort | null) {
  if (port) {
    const msg: MessageToParent = { message: "request-repository-exercises" }
    port.postMessage(msg)
  }
}

/**
 * Manages the iframe–parent protocol for the TMC exercise iframe.
 * Listens for: set-state, upload-result, prepare-answer, repository-exercises, test-results, set-language,
 * focus-first-invalid, paste-result, remove-paste-result.
 * set-state payloads include view_type (exercise-editor | answer-exercise | view-submission) and type-specific data.
 *
 * An answer is one uploaded archive, packed and uploaded when the parent sends `prepare-answer`
 * right before it stores the answer: a page view or an edit stores nothing.
 */
export function useIframeProtocol() {
  const iframeIdRef = useRef(v4().slice(0, 4))
  const iframeId = iframeIdRef.current
  const latestPublicSpecRequestRef = useRef(0)
  const latestSubmissionRequestRef = useRef(0)
  /** Uploads awaiting the parent's reply, by `requestId`. */
  const pendingUploadsRef = useRef(new Map<string, (reply: UploadResultMessage | null) => void>())
  /** What the editor opens without a draft: the previous submission's files, else the stub's. */
  const filesOpenedWithoutDraftRef = useRef<ExerciseFile[] | null>(null)
  /** Paste requests awaiting the parent's reply, by `requestId`. */
  const pendingPasteRequestsRef = useRef(new Map<string, PendingPasteRequest>())

  const debug = (message: string, ...optionalParams: unknown[]): void => {
    console.debug(`[tmc-iframe/${iframeId}]`, message, ...optionalParams)
  }

  const logError = (message: string, ...optionalParams: unknown[]): void => {
    console.error(`[tmc-iframe/${iframeId}]`, message, ...optionalParams)
  }

  const [state, setState] = useState<ExerciseIframeState | null>(null)
  const [archiveError, setArchiveError] = useState<AnswerArchiveError | null>(null)
  /** The language the posted reasons are in, so a switch posts them again. */
  const [language, setLanguage] = useState<string | null>(null)
  /** What was posted last; an equal message would tell the parent nothing new. */
  const lastPostedMessageRef = useRef<MessageToParent | null>(null)
  /** Bumped when the parent asks to focus what blocks sending. */
  const [focusFirstInvalidRequest, setFocusFirstInvalidRequest] = useState(0)
  const retryLoadRef = useRef<(() => void) | null>(null)

  const port = useExerciseServiceParentConnection((messageData) => {
    if (isMessageToIframe(messageData)) {
      debug("Received message:", messageData)
      if (messageData.message === "set-state") {
        // flushSync ensures the parent HeightTrackingContainer can measure DOM height synchronously
        // after these state updates; without it updates may be deferred and height tracking would be wrong.
        ReactDOM.flushSync(() => {
          if (messageData.view_type === "exercise-editor") {
            const editorState: ExerciseIframeState = {
              view_type: messageData.view_type,
              exercise_task_id: messageData.exercise_task_id,
              repository_exercises: messageData.repository_exercises || null,
              private_spec: messageData.data.private_spec as PrivateSpec,
            }
            // The parent sent this spec; only the teacher's edits go back.
            lastPostedMessageRef.current = currentStateMessage(editorState, translateBlocker)
            setState(editorState)
          } else if (messageData.view_type === "answer-exercise") {
            const newPublicSpec = messageData.data.public_spec as PublicSpec
            const previousArchive = messageData.data.previous_submission_files?.[0] ?? null
            const previousSubmission = messageData.data
              .previous_submission as ExerciseTaskSubmission | null
            const draftLocation =
              newPublicSpec.type === "browser" && messageData.user_information.signed_in
                ? {
                    key: draftKey(
                      messageData.user_information.pseudonymous_id,
                      messageData.exercise_task_id,
                    ),
                    basis: draftBasis(newPublicSpec.checksum, previousArchive?.id ?? null),
                  }
                : null
            const requestToken = ++latestPublicSpecRequestRef.current
            const seed = async () => {
              try {
                const { files, startingFiles } = await initialEditorFiles(
                  newPublicSpec,
                  previousArchive?.url ?? null,
                )
                if (requestToken !== latestPublicSpecRequestRef.current) {
                  return
                }
                if (draftLocation !== null) {
                  pruneDrafts()
                }
                const draft = draftLocation === null ? null : loadDraft(draftLocation.key)
                const restoreDraft = draft !== null && draft.basis === draftLocation?.basis
                if (draftLocation !== null && draft !== null && !restoreDraft) {
                  clearDraft(draftLocation.key)
                }
                filesOpenedWithoutDraftRef.current = files
                const publicSpecClone = cloneDeep(newPublicSpec)
                // Every set-state is answered, even with a message equal to the last one.
                lastPostedMessageRef.current = null
                setState((old) => ({
                  view_type: "answer-exercise" as const,
                  public_spec: publicSpecClone,
                  editor_files: restoreDraft ? draft.files : files,
                  starting_files: startingFiles,
                  draft: draftLocation,
                  // The previous archive is already a complete answer, so adopting it lets the
                  // student resubmit unchanged prior work in both modes.
                  uploaded_archive_id: restoreDraft ? null : (previousArchive?.id ?? null),
                  previous_submission: previousSubmission,
                  browser_test_run: null,
                  send_anyway_files: null,
                  // The mounted editor reports only when its activity changes.
                  activity: old?.view_type === "answer-exercise" ? old.activity : null,
                  can_create_paste: messageData.can_create_paste ?? false,
                }))
              } catch (error) {
                if (requestToken === latestPublicSpecRequestRef.current) {
                  logError("Failed to process public spec", error)
                  setArchiveError("load")
                }
              }
            }
            retryLoadRef.current = () => {
              setArchiveError(null)
              void seed()
            }
            setArchiveError(null)
            // Archive reads still running for the graded view must not report into the answer.
            latestSubmissionRequestRef.current++
            // Leaving the graded view: drop it now, or a failed load would leave the stale result
            // on screen instead of the load error.
            setState((old) => (old?.view_type === "answer-exercise" ? old : null))
            void seed()
          } else if (messageData.view_type === "view-submission") {
            const publicSpec = messageData.data.public_spec as PublicSpec
            const modelSolutionSpec = messageData.data
              .model_solution_spec as ModelSolutionSpec | null
            const archive = messageData.data.user_answer_files?.[0]
            const requestToken = ++latestSubmissionRequestRef.current
            setState({
              view_type: messageData.view_type,
              exercise_task_id: messageData.exercise_task_id,
              grading: messageData.data.grading,
              submitted_files: { status: archive ? "loading" : "unreadable" },
              submitted_archive_url: archive?.url ?? null,
              submitted_archive_download_url: archive?.download_url ?? null,
              submitted_archive_id: archive?.id ?? null,
              can_create_paste: messageData.can_create_paste ?? false,
              public_spec: publicSpec,
              model_solution_spec: modelSolutionSpec,
              model_solution_files: { status: "loading" },
            })
            setArchiveError(null)
            const readArchiveFiles = async (
              url: string,
              field: "submitted_files" | "model_solution_files",
            ): Promise<ArchiveFiles> => {
              try {
                return { status: "read", files: await fetchStudentFiles(url, publicSpec) }
              } catch (error) {
                logError(`Failed to read the archive for ${field}`, error)
                return { status: "unreadable" }
              }
            }
            const showArchiveFiles = (
              field: "submitted_files" | "model_solution_files",
              files: ArchiveFiles,
            ) =>
              setState((old) =>
                old?.view_type === "view-submission" ? { ...old, [field]: files } : old,
              )
            if (archive) {
              void readArchiveFiles(archive.url, "submitted_files").then((files) => {
                if (requestToken === latestSubmissionRequestRef.current) {
                  showArchiveFiles("submitted_files", files)
                }
              })
            }
            if (modelSolutionSpec) {
              const showModelSolution = async () => {
                const files = await readArchiveFiles(
                  modelSolutionSpec.solution_download_url,
                  "model_solution_files",
                )
                if (requestToken !== latestSubmissionRequestRef.current) {
                  return
                }
                // A failed read is an archive error, so the student can retry it.
                if (files.status === "read") {
                  showArchiveFiles("model_solution_files", files)
                } else {
                  setArchiveError("model-solution")
                }
              }
              retryLoadRef.current = () => {
                setArchiveError(null)
                void showModelSolution()
              }
              void showModelSolution()
            }
          } else {
            logError("Unknown view type received from parent")
          }
        })
      } else if (messageData.message === "upload-result") {
        const pending = pendingUploadsRef.current.get(messageData.requestId)
        if (pending === undefined) {
          debug("Ignoring upload result for an unknown request", messageData.requestId)
          return
        }
        pendingUploadsRef.current.delete(messageData.requestId)
        pending(messageData)
      } else if (messageData.message === "prepare-answer") {
        const { requestId } = messageData
        preparingRef.current = preparingRef.current
          .then(() => prepareAnswer(requestId))
          .catch((error: unknown) => logError("Failed to prepare the answer", error))
      } else if (
        messageData.message === "paste-result" ||
        messageData.message === "remove-paste-result"
      ) {
        const pending = pendingPasteRequestsRef.current.get(messageData.requestId)
        if (pending === undefined) {
          debug("Ignoring a reply to an unknown paste request", messageData.requestId)
          return
        }
        pendingPasteRequestsRef.current.delete(messageData.requestId)
        pending(messageData)
      } else if (messageData.message === "repository-exercises") {
        setState((oldState) => {
          if (oldState && oldState.view_type === "exercise-editor") {
            const sorted = orderBy(messageData.repository_exercises, (re) => re.part + re.name)
            return { ...oldState, repository_exercises: sorted }
          }
          return oldState
        })
      } else if (messageData.message === "dialog-response") {
        // Answered by the useParentDialog client, which listens on the same port.
      } else if (messageData.message === "test-results") {
        // Answers are tested in the browser; the host's test service is not used.
      } else if (messageData.message === "focus-first-invalid") {
        setFocusFirstInvalidRequest((request) => request + 1)
      } else if (messageData.message === "set-language") {
        const newLanguage = messageData.data
        document.documentElement.lang = newLanguage
        void changeLanguage(newLanguage).then(() => setLanguage(newLanguage))
      } else {
        logError("Unexpected message from parent")
      }
    } else {
      logError("Frame received an unknown message from message port")
    }
  })

  useEffect(() => {
    if (!port) {
      return
    }
    const message = currentStateMessage(state, translateBlocker, archiveError)
    if (message === null) {
      // After a view without an answer, the next answer is posted even if unchanged.
      lastPostedMessageRef.current = null
      return
    }
    if (isEqual(message, lastPostedMessageRef.current)) {
      return
    }
    lastPostedMessageRef.current = message
    console.info("Posting message to parent")
    port.postMessage(message)
  }, [port, state, archiveError, language])

  const answerFiles = state?.view_type === "answer-exercise" ? state.editor_files : null
  const draftTarget = state?.view_type === "answer-exercise" ? state.draft : null

  // Saved at once: an edit made just before the student leaves must survive.
  useEffect(() => {
    if (answerFiles === null || answerFiles.length === 0 || draftTarget === null) {
      return
    }
    // A draft of what the editor opens anyway would outlive a template update. A reset to the
    // stub after a submission differs from that, so it is kept.
    if (isEqual(answerFiles, filesOpenedWithoutDraftRef.current)) {
      clearDraft(draftTarget.key)
    } else {
      saveDraft(draftTarget.key, answerFiles, draftTarget.basis)
    }
  }, [answerFiles, draftTarget])

  const stateRef = useRef(state)
  const archiveErrorRef = useRef(archiveError)
  useEffect(() => {
    stateRef.current = state
    archiveErrorRef.current = archiveError
  }, [state, archiveError])
  /** Prepares run one after another, so each starts from what the previous one stored. */
  const preparingRef = useRef<Promise<void>>(Promise.resolve())

  /** Uploads `archive` through the parent; null when it failed or the port went away. */
  const uploadArchive = (archive: File): Promise<string | null> =>
    new Promise((resolve) => {
      if (port === null) {
        resolve(null)
        return
      }
      const requestId = v4()
      pendingUploadsRef.current.set(requestId, (reply) => {
        if (reply?.success !== true) {
          logError("Failed to upload the answer", reply?.success === false ? reply.error : null)
          resolve(null)
          return
        }
        resolve(reply.files[0]?.id ?? null)
      })
      const request: MessageToParent = { message: "file-upload", requestId, files: [archive] }
      port.postMessage(request)
    })

  /**
   * Answers `prepare-answer`: uploads the browser answer's archive unless the one it names is
   * current, posts the answer naming it, then replies.
   */
  const prepareAnswer = async (requestId: string) => {
    const reply = (outcome: { success: true } | { success: false; error: string }) => {
      const message: AnswerPreparedMessage = { message: "answer-prepared", requestId, ...outcome }
      port?.postMessage(message)
    }
    if (archiveErrorRef.current === "load") {
      reply({ success: false, error: translateBlocker("send-blocked-load-failed") })
      return
    }
    const current = stateRef.current
    if (
      current?.view_type !== "answer-exercise" ||
      current.public_spec.type !== "browser" ||
      current.uploaded_archive_id !== null ||
      current.editor_files.length === 0
    ) {
      reply({ success: true })
      return
    }
    const files = current.editor_files
    let archiveId: string | null = null
    try {
      const archive = await packAnswerArchive(
        current.public_spec.archive_prefix ?? FALLBACK_ARCHIVE_PREFIX,
        files,
      )
      archiveId = await uploadArchive(archive)
    } catch (error) {
      logError("Failed to pack the answer", error)
    }
    if (archiveId === null) {
      reply({ success: false, error: translateGlobally("answer-prepare-failed") })
      return
    }
    // Posted here rather than from the state, so the parent has it before the reply, even when the
    // student edited meanwhile: the archive is what was on screen when sending began.
    const prepared = currentStateMessage(
      { ...current, uploaded_archive_id: archiveId },
      translateBlocker,
    )
    if (prepared !== null) {
      lastPostedMessageRef.current = prepared
      port?.postMessage(prepared)
    }
    const uploadedId = archiveId
    const withArchive = (old: ExerciseIframeState | null) =>
      old?.view_type === "answer-exercise" && isEqual(old.editor_files, files)
        ? { ...old, uploaded_archive_id: uploadedId }
        : old
    // Also now, not on the next render: a prepare queued behind this one reads it at once.
    stateRef.current = withArchive(stateRef.current)
    setState(withArchive)
    reply({ success: true })
    // An edit made during the upload is not in the archive; the parent must not keep reading the
    // prepared answer as the current one.
    const latest = stateRef.current
    if (latest?.view_type === "answer-exercise" && !isEqual(latest.editor_files, files)) {
      const message = currentStateMessage(latest, translateBlocker, archiveErrorRef.current)
      if (message !== null) {
        lastPostedMessageRef.current = message
        port?.postMessage(message)
      }
    }
  }

  // A reply cannot arrive over a closed port, so its requests would otherwise wait forever.
  useEffect(() => {
    const pastes = pendingPasteRequestsRef.current
    const uploads = pendingUploadsRef.current
    return () => {
      for (const settle of [...pastes.values(), ...uploads.values()]) {
        settle(null)
      }
      pastes.clear()
      uploads.clear()
    }
  }, [port])

  /** Sends a paste request and waits for the parent's reply; `null` when the port went away. */
  const requestPaste = (
    message: CreatePasteMessage | RemovePasteMessage,
  ): Promise<PasteReply | null> =>
    new Promise((resolve) => {
      if (port === null) {
        resolve(null)
        return
      }
      pendingPasteRequestsRef.current.set(message.requestId, resolve)
      port.postMessage(message)
    })

  /** Asks the parent for a link to share the answer the parent holds; resolves with the link. */
  const createPaste = async (): Promise<PasteLink> => {
    const reply = await requestPaste({ message: "create-paste", requestId: v4() })
    if (reply === null || reply.message !== "paste-result") {
      throw new PasteError("", null)
    }
    if (!reply.success) {
      throw new PasteError(reply.error, reply.retryAfterSeconds ?? null)
    }
    return { url: reply.url, pasteId: reply.pasteId }
  }

  /** Asks the parent to remove a link `createPaste` made, so it no longer opens. */
  const removePaste = async (pasteId: string): Promise<void> => {
    const reply = await requestPaste({ message: "remove-paste", requestId: v4(), pasteId })
    if (reply === null || reply.message !== "remove-paste-result") {
      throw new PasteError("", null)
    }
    if (!reply.success) {
      throw new PasteError(reply.error, null)
    }
  }

  const openParentDialog = useParentDialog(port)

  /** Asks the parent to download the answer file `fileId`, in any form the archive endpoint repacks to. */
  const downloadAnswer = (fileId: string) => {
    if (port !== null) {
      requestAnswerFileDownload(port, {
        fileId,
        // oxlint-disable-next-line i18next/no-literal-string -- format names
        formats: ["tar.zst", "zip"],
        canIncludeTemplate: true,
      })
    }
  }

  return {
    port,
    state,
    createPaste,
    removePaste,
    downloadAnswer,
    openParentDialog,
    archiveError,
    retryArchiveOperation: () => retryLoadRef.current?.(),
    setStateAndSend: setState,
    setAnswerFiles: (files: ExerciseFile[]) =>
      setState((old) =>
        old?.view_type === "answer-exercise"
          ? { ...old, editor_files: files, uploaded_archive_id: null }
          : old,
      ),
    focusFirstInvalidRequest,
    recordBrowserTestRun: (files: ExerciseFile[], outcome: BrowserTestOutcome) =>
      setState((old) =>
        old?.view_type === "answer-exercise"
          ? { ...old, browser_test_run: { files, outcome } }
          : old,
      ),
    allowSendingAnyway: (files: ExerciseFile[]) =>
      setState((old) =>
        old?.view_type === "answer-exercise" ? { ...old, send_anyway_files: files } : old,
      ),
    setAnswerActivity: (activity: AnswerActivity | null) =>
      setState((old) =>
        old?.view_type === "answer-exercise" && old.activity !== activity
          ? { ...old, activity }
          : old,
      ),
    requestRepositoryExercises: () => requestRepoExercises(port),
  }
}
