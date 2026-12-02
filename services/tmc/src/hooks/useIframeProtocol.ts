import { changeLanguage, t as translateGlobally } from "i18next"
import { cloneDeep, isEqual } from "lodash"
import { orderBy } from "natural-orderby"
import { useEffect, useRef, useState } from "react"
import ReactDOM from "react-dom"
import { useDebounce } from "use-debounce"
import { v4 } from "uuid"

import type { UploadResultMessage } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import { isMessageToIframe } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types.guard"
import useExerciseServiceParentConnection from "@/shared-module/exercise-react/react/hooks/useExerciseServiceParentConnection"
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
import { type BrowserTestOutcome, sendGateStatus } from "@/util/sendGate"
import type {
  ExerciseFile,
  ExerciseIframeState,
  MessageToParent,
  ModelSolutionSpec,
  PrivateSpec,
  PublicSpec,
} from "@/util/stateInterfaces"

/**
 * How long the browser editor must be idle before its files are packed, uploaded and saved as a
 * draft. Every upload is stored, so keystroke bursts have to collapse into one; Submit waits for it.
 */
const PACK_IDLE_MS = 800

/** Archive prefix for a spec that names none; consumers ignore the prefix. */
const FALLBACK_ARCHIVE_PREFIX = "exercise"

/**
 * Which archive operation failed: reading the answer the editor starts from or storing the edited
 * one (either leaves the answer unsubmittable until a retry succeeds), or reading the revealed
 * model solution.
 */
export type AnswerArchiveError = "load" | "save" | "model-solution"

/** Translates a reason the answer cannot be sent yet; the parent shows it as is. */
export type TranslateBlocker = (
  key: "send-blocked-untested" | "send-blocked-tests-failed" | "send-blocked-saving",
) => string

/**
 * The current state of the iframe as the parent needs it: the answer's archive, or nothing yet.
 *
 * An answer names its archive in `files` and carries no data of its own. It is invalid, with the
 * reason in `validityMessages`, until its archive is stored and its browser tests allow sending
 * (see `sendGateStatus`). Null means this view has no current state to report.
 */
export function currentStateMessage(
  state: ExerciseIframeState | null,
  t: TranslateBlocker,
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
  if (state?.view_type === "answer-exercise") {
    const archiveId = state.uploaded_archive_id
    const gate = sendGateStatus(state)
    const blocker =
      gate === "untested"
        ? t("send-blocked-untested")
        : gate === "tests-failed"
          ? t("send-blocked-tests-failed")
          : archiveId === null && state.public_spec.type === "browser"
            ? t("send-blocked-saving")
            : null
    return {
      message: "current-state",
      data: null,
      ...(archiveId === null ? {} : { files: [archiveId] }),
      valid: archiveId !== null && blocker === null,
      ...(blocker === null ? {} : { validityMessages: [blocker] }),
    }
  }
  return null
}

function sendFileUploadMsg(port: MessagePort | null, files: readonly File[]): string | null {
  if (!port) {
    return null
  }
  const requestId = v4()
  const fileUploadRequest: MessageToParent = {
    message: "file-upload",
    requestId,
    files: [...files],
  }
  port.postMessage(fileUploadRequest)
  return requestId
}

function requestRepoExercises(port: MessagePort | null) {
  if (port) {
    const msg: MessageToParent = { message: "request-repository-exercises" }
    port.postMessage(msg)
  }
}

/**
 * Manages the iframe–parent protocol for the TMC exercise iframe.
 * Listens for: set-state, upload-result, repository-exercises, test-results, set-language,
 * focus-first-invalid.
 * set-state payloads include view_type (exercise-editor | answer-exercise | view-submission) and type-specific data.
 *
 * An answer is one uploaded archive: browser edits are packed and uploaded after a short idle
 * (see {@link PACK_IDLE_MS}) and the answer stays invalid until that upload's id is in hand.
 */
export function useIframeProtocol() {
  const iframeIdRef = useRef(v4().slice(0, 4))
  const iframeId = iframeIdRef.current
  const latestPublicSpecRequestRef = useRef(0)
  const latestSubmissionRequestRef = useRef(0)
  const pendingFileUploadRequestIdRef = useRef<string | null>(null)
  /** What the editor opens without a draft: the previous submission's files, else the stub's. */
  const filesOpenedWithoutDraftRef = useRef<ExerciseFile[] | null>(null)
  const packedFilesRef = useRef<ExerciseFile[] | null>(null)
  const latestPackRequestRef = useRef(0)

  const debug = (message: string, ...optionalParams: unknown[]): void => {
    console.debug(`[tmc-iframe/${iframeId}]`, message, ...optionalParams)
  }

  const logError = (message: string, ...optionalParams: unknown[]): void => {
    console.error(`[tmc-iframe/${iframeId}]`, message, ...optionalParams)
  }

  const [state, setState] = useState<ExerciseIframeState | null>(null)
  const [fileUploadResponse, setFileUploadResponse] = useState<UploadResultMessage | null>(null)
  const [archiveError, setArchiveError] = useState<AnswerArchiveError | null>(null)
  const [saveAttempt, setSaveAttempt] = useState(0)
  /** Bumped when the parent asks to focus what blocks sending. */
  const [focusFirstInvalidRequest, setFocusFirstInvalidRequest] = useState(0)
  const retryLoadRef = useRef<(() => void) | null>(null)

  const setStateAndSend = (
    port: MessagePort | null,
    updater: (state: ExerciseIframeState | null) => ExerciseIframeState | null,
  ) => {
    if (!port) {
      return
    }
    setState((old) => {
      const newState = updater(old)
      const message = currentStateMessage(newState, (key) => translateGlobally(key))
      if (message) {
        console.info("Posting message to parent")
        port.postMessage(message)
      }
      return newState
    })
  }

  const port = useExerciseServiceParentConnection((messageData, messagePort) => {
    if (isMessageToIframe(messageData)) {
      debug("Received message:", messageData)
      if (messageData.message === "set-state") {
        // flushSync ensures the parent HeightTrackingContainer can measure DOM height synchronously
        // after these state updates; without it updates may be deferred and height tracking would be wrong.
        ReactDOM.flushSync(() => {
          if (messageData.view_type === "exercise-editor") {
            setState({
              view_type: messageData.view_type,
              exercise_task_id: messageData.exercise_task_id,
              repository_exercises: messageData.repository_exercises || null,
              private_spec: messageData.data.private_spec as PrivateSpec,
            })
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
                setStateAndSend(messagePort, () => ({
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
            setArchiveError(null)
            setState({
              view_type: messageData.view_type,
              exercise_task_id: messageData.exercise_task_id,
              grading: messageData.data.grading,
              submitted_files: [],
              submitted_archive_url: archive?.url ?? null,
              public_spec: publicSpec,
              model_solution_spec: modelSolutionSpec,
              model_solution_files: [],
            })
            const showArchiveFiles = async (
              url: string,
              field: "submitted_files" | "model_solution_files",
            ) => {
              try {
                const files = await fetchStudentFiles(url, publicSpec)
                if (requestToken === latestSubmissionRequestRef.current) {
                  setState((old) =>
                    old?.view_type === "view-submission" ? { ...old, [field]: files } : old,
                  )
                }
                return true
              } catch (error) {
                logError(`Failed to read the archive for ${field}`, error)
                return false
              }
            }
            if (archive) {
              void showArchiveFiles(archive.url, "submitted_files")
            }
            if (modelSolutionSpec) {
              const showModelSolution = async () => {
                if (
                  !(await showArchiveFiles(
                    modelSolutionSpec.solution_download_url,
                    "model_solution_files",
                  )) &&
                  requestToken === latestSubmissionRequestRef.current
                ) {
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
        if (messageData.requestId !== pendingFileUploadRequestIdRef.current) {
          debug("Ignoring upload result for an unknown request", messageData.requestId)
          return
        }
        pendingFileUploadRequestIdRef.current = null
        setFileUploadResponse(messageData)
        if (messageData.success) {
          const uploadedFile = messageData.files[0]
          if (!uploadedFile) {
            logError("Upload succeeded without a stored file result")
            setArchiveError("save")
            return
          }
          const packedFiles = packedFilesRef.current
          setArchiveError(null)
          setStateAndSend(messagePort, (old) => {
            if (old?.view_type !== "answer-exercise") {
              return old
            }
            if (packedFiles !== null && packedFiles !== old.editor_files) {
              // A newer pack is on its way; this archive would report work the student has
              // already moved past.
              return old
            }
            return { ...old, uploaded_archive_id: uploadedFile.id }
          })
        } else {
          logError("Failed to upload:", messageData.error)
          setArchiveError("save")
        }
      } else if (messageData.message === "repository-exercises") {
        setState((oldState) => {
          if (oldState && oldState.view_type === "exercise-editor") {
            const sorted = orderBy(messageData.repository_exercises, (re) => re.part + re.name)
            return { ...oldState, repository_exercises: sorted }
          }
          return oldState
        })
      } else if (messageData.message === "test-results") {
        // Answers are tested in the browser; the host's test service is not used.
      } else if (messageData.message === "focus-first-invalid") {
        setFocusFirstInvalidRequest((request) => request + 1)
      } else if (messageData.message === "set-language") {
        document.documentElement.lang = messageData.data
        // Re-posts the state so the host shows why sending is blocked in the new language.
        void changeLanguage(messageData.data).then(() => setStateAndSend(messagePort, (s) => s))
      } else {
        logError("Unexpected message from parent")
      }
    } else {
      logError("Frame received an unknown message from message port")
    }
  })

  const answerToPack =
    state?.view_type === "answer-exercise" && state.uploaded_archive_id === null ? state : null
  const filesToPack = answerToPack?.editor_files ?? null
  const [debouncedFilesToPack] = useDebounce(filesToPack, PACK_IDLE_MS)
  const archivePrefix = answerToPack?.public_spec.archive_prefix ?? FALLBACK_ARCHIVE_PREFIX
  const draftTarget = answerToPack?.draft ?? null

  // Not debounced like the upload: an edit made just before the student leaves must survive.
  useEffect(() => {
    if (filesToPack === null || filesToPack.length === 0 || draftTarget === null) {
      return
    }
    // A draft of what the editor opens anyway would outlive a template update. A reset to the
    // stub after a submission differs from that, so it is kept.
    if (isEqual(filesToPack, filesOpenedWithoutDraftRef.current)) {
      clearDraft(draftTarget.key)
    } else {
      saveDraft(draftTarget.key, filesToPack, draftTarget.basis)
    }
  }, [filesToPack, draftTarget])

  useEffect(() => {
    if (debouncedFilesToPack === null || debouncedFilesToPack.length === 0) {
      return
    }
    const packToken = ++latestPackRequestRef.current
    const packAndUpload = async () => {
      try {
        const archive = await packAnswerArchive(archivePrefix, debouncedFilesToPack)
        if (packToken !== latestPackRequestRef.current) {
          return
        }
        packedFilesRef.current = debouncedFilesToPack
        pendingFileUploadRequestIdRef.current = sendFileUploadMsg(port, [archive])
      } catch (error) {
        if (packToken !== latestPackRequestRef.current) {
          return
        }
        logError("Failed to pack the answer for upload", error)
        setArchiveError("save")
      }
    }
    setArchiveError(null)
    void packAndUpload()
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- run per debounced edit and per retry, not per render
  }, [debouncedFilesToPack, saveAttempt])

  return {
    port,
    state,
    fileUploadResponse,
    archiveError,
    retryArchiveOperation: () => {
      if (archiveError === "load" || archiveError === "model-solution") {
        retryLoadRef.current?.()
      } else {
        setSaveAttempt((attempt) => attempt + 1)
      }
    },
    setStateAndSend: (updater: (s: ExerciseIframeState | null) => ExerciseIframeState | null) =>
      setStateAndSend(port, updater),
    setAnswerFiles: (files: ExerciseFile[]) =>
      setStateAndSend(port, (old) =>
        old?.view_type === "answer-exercise"
          ? { ...old, editor_files: files, uploaded_archive_id: null }
          : old,
      ),
    focusFirstInvalidRequest,
    recordBrowserTestRun: (files: ExerciseFile[], outcome: BrowserTestOutcome) =>
      setStateAndSend(port, (old) =>
        old?.view_type === "answer-exercise"
          ? { ...old, browser_test_run: { files, outcome } }
          : old,
      ),
    allowSendingAnyway: (files: ExerciseFile[]) =>
      setStateAndSend(port, (old) =>
        old?.view_type === "answer-exercise" ? { ...old, send_anyway_files: files } : old,
      ),
    sendFileUploadMessage: (file: File) => {
      packedFilesRef.current = null
      pendingFileUploadRequestIdRef.current = sendFileUploadMsg(port, [file])
    },
    requestRepositoryExercises: () => requestRepoExercises(port),
  }
}
