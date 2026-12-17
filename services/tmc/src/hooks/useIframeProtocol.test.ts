import { MessageChannel } from "node:worker_threads"

import { Zstd } from "@hpcc-js/wasm-zstd"
import { act, renderHook, waitFor } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { AnswerFileRef } from "@/shared-module/exercise-protocol/core/exercise-service-protocol-types"
import { packAnswerArchive, tarStudentFiles } from "@/util/canonicalArchive"
import type { RepositoryExercise } from "@/util/exerciseServiceApi"
import { draftBasis, draftKey, loadDraft, saveDraft } from "@/util/localDraft"
import { PasteError, type PasteLink } from "@/util/paste"
import type { AnswerExerciseState, PrivateSpec, PublicSpec } from "@/util/stateInterfaces"

vi.mock("@/util/canonicalArchive", async (importOriginal) => {
  const original = await importOriginal<typeof import("@/util/canonicalArchive")>()
  return { ...original, packAnswerArchive: vi.fn(original.packAnswerArchive) }
})

import { currentStateMessage, useIframeProtocol } from "./useIframeProtocol"

const REPOSITORY_EXERCISE: RepositoryExercise = {
  id: "e48717c3-fd7d-41e9-a2e5-36ce06fcd943",
  repository_id: "4d24291f-dd61-43cc-83e2-4707a7278425",
  part: "part01",
  name: "ex01",
  repository_url: "https://github.com/testmycode/tmc-testcourse",
  checksum: [1, 2, 3, 4],
  download_url: "http://files.example/template.tar.zst",
}

const PRIVATE_SPEC: PrivateSpec = { type: "browser", repository_exercise: REPOSITORY_EXERCISE }

const PUBLIC_SPEC: PublicSpec = {
  type: "browser",
  archive_name: "part01-ex01.tar.zst",
  stub_download_url: "http://files.example/stub.tar.zst",
  student_file_paths: [],
  checksum: "abc",
}

/** Editor mode has no in-browser editor, so seeding reads no archive and needs no network. */
const EDITOR_PUBLIC_SPEC: PublicSpec = { ...PUBLIC_SPEC, type: "editor" }

const answerState = (uploadedArchiveId: string | null): AnswerExerciseState => ({
  view_type: "answer-exercise",
  public_spec: PUBLIC_SPEC,
  editor_files: [{ filepath: "src/main.py", contents: "print(1)" }],
  starting_files: [{ filepath: "src/main.py", contents: "" }],
  draft: null,
  uploaded_archive_id: uploadedArchiveId,
  previous_submission: null,
  browser_test_run: null,
  send_anyway_files: null,
  activity: null,
  can_create_paste: false,
})

/** Returns the key, so assertions name the message rather than its wording. */
const t = (key: string) => key

const TESTED_SPEC: PublicSpec = {
  ...PUBLIC_SPEC,
  browser_test: { runtime: "python", script: "print('tests')" },
}

const tested = (overrides: Partial<AnswerExerciseState>): AnswerExerciseState => ({
  ...answerState("6b1c1f5e-08a1-4d0e-9f2b-3b6dd2f1c001"),
  public_spec: TESTED_SPEC,
  ...overrides,
})

describe("currentStateMessage", () => {
  it("reports an answer as the single archive it consists of, with no data of its own", () => {
    expect(currentStateMessage(answerState("6b1c1f5e-08a1-4d0e-9f2b-3b6dd2f1c001"), t)).toEqual({
      message: "current-state",
      data: null,
      files: ["6b1c1f5e-08a1-4d0e-9f2b-3b6dd2f1c001"],
      valid: true,
    })
  })

  // The archive is uploaded when the parent prepares the answer, not before.
  it("reports an edited answer with no archive yet as valid, naming no files", () => {
    expect(currentStateMessage(answerState(null), t)).toEqual({
      message: "current-state",
      data: null,
      valid: true,
    })
  })

  it("lets the untouched stub be sent", () => {
    const stub = answerState(null).starting_files ?? []
    expect(currentStateMessage({ ...answerState(null), editor_files: stub }, t)).toMatchObject({
      valid: true,
    })
  })

  describe("with browser tests", () => {
    const files = tested({}).editor_files

    it("blocks sending until the tests have run on the current code", () => {
      expect(currentStateMessage(tested({}), t)).toMatchObject({
        valid: false,
        validityMessages: ["send-blocked-untested"],
      })
      expect(
        currentStateMessage(
          tested({
            browser_test_run: {
              files: [{ filepath: "src/main.py", contents: "print(0)" }],
              outcome: "passed",
            },
          }),
          t,
        ),
      ).toMatchObject({ valid: false, validityMessages: ["send-blocked-untested"] })
    })

    it("allows sending once the tests pass, or produced no results", () => {
      for (const outcome of ["passed", "inconclusive"] as const) {
        expect(
          currentStateMessage(tested({ browser_test_run: { files, outcome } }), t),
        ).toMatchObject({ valid: true })
      }
    })

    it("blocks failed code unless the student chose to send it anyway", () => {
      const failed = tested({ browser_test_run: { files, outcome: "failed" } })
      expect(currentStateMessage(failed, t)).toMatchObject({
        valid: false,
        validityMessages: ["send-blocked-tests-failed"],
      })
      expect(currentStateMessage({ ...failed, send_anyway_files: files }, t)).toMatchObject({
        valid: true,
      })
    })

    it("blocks a timed-out run like failed tests, until the student sends it anyway", () => {
      const timedOut = tested({ browser_test_run: { files, outcome: "timed-out" } })
      expect(currentStateMessage(timedOut, t)).toMatchObject({
        valid: false,
        validityMessages: ["send-blocked-timed-out"],
      })
      expect(currentStateMessage({ ...timedOut, send_anyway_files: files }, t)).toMatchObject({
        valid: true,
      })
    })

    it("says what to wait for while the editor loads, a program runs or tests run", () => {
      for (const [activity, reason] of [
        ["editor-loading", "send-blocked-editor-loading"],
        ["running", "send-blocked-running"],
        ["testing", "send-blocked-testing"],
      ] as const) {
        expect(currentStateMessage(tested({ activity }), t)).toMatchObject({
          valid: false,
          validityMessages: [reason],
        })
      }
      const failed = tested({ browser_test_run: { files, outcome: "failed" } })
      expect(currentStateMessage({ ...failed, activity: "testing" }, t)).toMatchObject({
        validityMessages: ["send-blocked-testing"],
      })
    })

    it("does not block passed code while the student runs it", () => {
      const passed = tested({ browser_test_run: { files, outcome: "passed" } })
      expect(currentStateMessage({ ...passed, activity: "running" }, t)).toMatchObject({
        valid: true,
      })
    })

    it("does not wait for tests that cannot run on a notebook", () => {
      const notebook = [{ filepath: "src/main.ipynb", contents: "{}" }]
      expect(
        currentStateMessage(tested({ editor_files: notebook, starting_files: notebook }), t),
      ).toMatchObject({ valid: true })
    })
  })

  it("reports a failed load before there is an answer, so the parent does not ask for one", () => {
    expect(currentStateMessage(null, t, "load")).toEqual({
      message: "current-state",
      data: null,
      valid: false,
      validityMessages: ["send-blocked-load-failed"],
    })
    expect(currentStateMessage(null, t)).toBeNull()
  })

  it("says an answer without files cannot be sent until the exercise is fixed", () => {
    expect(currentStateMessage({ ...answerState(null), editor_files: [] }, t)).toMatchObject({
      valid: false,
      validityMessages: ["send-blocked-no-files"],
    })
  })

  it("never sends a Visual Studio Code answer from the page, even with a previous archive", () => {
    expect(
      currentStateMessage(
        {
          ...answerState("6b1c1f5e-08a1-4d0e-9f2b-3b6dd2f1c001"),
          public_spec: EDITOR_PUBLIC_SPEC,
        },
        t,
      ),
    ).toEqual({
      message: "current-state",
      data: null,
      valid: false,
      validityMessages: ["send-blocked-vscode"],
      submittedElsewhere: true,
    })
  })

  it("reports the exercise editor's private spec and that it references no files", () => {
    expect(
      currentStateMessage(
        {
          view_type: "exercise-editor",
          exercise_task_id: "8a0a5d4c-5f0f-4d0e-9f2b-3b6dd2f1c002",
          repository_exercises: null,
          private_spec: PRIVATE_SPEC,
        },
        t,
      ),
    ).toEqual({
      message: "current-state",
      data: { private_spec: PRIVATE_SPEC },
      private_spec_files: [],
      valid: true,
    })
  })

  it("reports the repository exercise only once the teacher has picked one", () => {
    expect(
      currentStateMessage(
        {
          view_type: "exercise-editor",
          exercise_task_id: "8a0a5d4c-5f0f-4d0e-9f2b-3b6dd2f1c002",
          repository_exercises: null,
          private_spec: PRIVATE_SPEC,
          picked_repository_exercise_id: REPOSITORY_EXERCISE.id,
        },
        t,
      ),
    ).toMatchObject({ repository_exercise_id: REPOSITORY_EXERCISE.id })
  })

  it("reports nothing for an exercise editor without a private spec", () => {
    expect(
      currentStateMessage(
        {
          view_type: "exercise-editor",
          exercise_task_id: "8a0a5d4c-5f0f-4d0e-9f2b-3b6dd2f1c002",
          repository_exercises: null,
          private_spec: null,
        },
        t,
      ),
    ).toBeNull()
  })

  it("reports nothing while viewing a submission, which is not an answer being written", () => {
    expect(
      currentStateMessage(
        {
          view_type: "view-submission",
          exercise_task_id: "8a0a5d4c-5f0f-4d0e-9f2b-3b6dd2f1c002",
          grading: null,
          submitted_files: { status: "unreadable" },
          submitted_archive_url: null,
          submitted_archive_download_url: null,
          submitted_archive_id: null,
          can_create_paste: false,
          public_spec: PUBLIC_SPEC,
          model_solution_spec: null,
          model_solution_files: { status: "loading" },
        },
        t,
      ),
    ).toBeNull()
  })
})

const openHostChannels: MessageChannel[] = []

afterEach(() => {
  openHostChannels.splice(0).forEach((channel) => {
    channel.port1.close()
    channel.port2.close()
  })
})

/**
 * Drives the parent side of the handshake and collects what the iframe posts back.
 *
 * jsdom's own MessagePort cannot deliver messages (the test setup replaces MessageChannel with an
 * inert stub), so the port pair comes from Node.
 */
function connectAsHost(): {
  postAndSettle: (message: unknown) => Promise<void>
  received: unknown[]
} {
  const channel = new MessageChannel()
  openHostChannels.push(channel)
  const received: unknown[] = []
  channel.port1.on("message", (message) => received.push(message))
  const handshake = new Event("message")
  Object.assign(handshake, { source: window.parent, ports: [channel.port2] })
  act(() => {
    window.dispatchEvent(handshake)
  })
  return {
    postAndSettle: async (message) => {
      channel.port1.postMessage(message)
      // Both the port delivery and the iframe's reply cross the event loop.
      await new Promise((resolve) => {
        setTimeout(resolve, 0)
      })
    },
    received,
  }
}

const TASK_ID = "2c7d2b3a-6f2e-4f1e-9a5e-8f2f5c1a9b01"
const USER_ID = "6a1c9f2e-4b8d-4a0c-8e1f-2d3c4b5a6f02"

const setStateMessage = (
  previousSubmissionFiles: AnswerFileRef[],
  publicSpec: PublicSpec = EDITOR_PUBLIC_SPEC,
) => ({
  message: "set-state",
  view_type: "answer-exercise",
  exercise_task_id: TASK_ID,
  user_information: { pseudonymous_id: USER_ID, signed_in: true },
  data: {
    public_spec: publicSpec,
    // A tmc answer has no data of its own; the host passes the answer's data here.
    previous_submission: null,
    previous_submission_files: previousSubmissionFiles,
  },
})

const PREVIOUS_ARCHIVE: AnswerFileRef = {
  id: "0d0a8f74-1f7a-4c0b-9c2e-16f1a1c0f003",
  url: "http://files.example/previous.tar.zst",
  name: "submission.tar.zst",
  mime: "application/x-zstd-compressed-tar",
}

const uploadRequests = (host: { received: unknown[] }) =>
  host.received.filter((m) => (m as { message?: string }).message === "file-upload") as {
    requestId: string
    files: File[]
  }[]

const sentRequest = (host: { received: unknown[] }, kind = "create-paste") =>
  host.received.find((message) => (message as { message?: string }).message === kind) as
    | { requestId: string; pasteId?: string }
    | undefined

const askForLink = async (result: {
  current: ReturnType<typeof useIframeProtocol>
}): Promise<{ link: Promise<PasteLink> }> => {
  let link: Promise<PasteLink> | undefined
  await act(async () => {
    link = result.current.createPaste()
    await new Promise<void>((resolve) => {
      setTimeout(resolve, 0)
    })
  })
  if (link === undefined) {
    throw new Error("createPaste was not called")
  }
  // Wrapped, or awaiting the helper would wait for the parent's reply.
  return { link }
}

describe("useIframeProtocol", () => {
  it("posts a Visual Studio Code answer as one sent from there, with or without a previous one", async () => {
    for (const previous of [[PREVIOUS_ARCHIVE], []]) {
      renderHook(() => useIframeProtocol())
      const host = connectAsHost()

      await act(() => host.postAndSettle(setStateMessage(previous)))

      // i18next is not initialised here; the reason keys are checked in the currentStateMessage tests.
      expect(host.received.at(-1)).toEqual({
        message: "current-state",
        data: null,
        valid: false,
        validityMessages: [undefined],
        submittedElsewhere: true,
      })
    }
  })

  it("posts the reason when the answer's files cannot be loaded", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.resolve(new Response(null, { status: 404 }))),
    )
    try {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()

      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], PUBLIC_SPEC)))

      await waitFor(() => expect(result.current.archiveError).toBe("load"))
      // i18next is not initialised here; the reason keys are checked in the currentStateMessage tests.
      expect(host.received.at(-1)).toEqual({
        message: "current-state",
        data: null,
        valid: false,
        validityMessages: [undefined],
      })
    } finally {
      vi.unstubAllGlobals()
    }
  })

  it("shows the load error instead of the graded answer when the answer to retry cannot be read", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.resolve(new Response(null, { status: 404 }))),
    )
    try {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() =>
        host.postAndSettle({
          message: "set-state",
          view_type: "view-submission",
          exercise_task_id: TASK_ID,
          user_information: { pseudonymous_id: USER_ID, signed_in: true },
          data: {
            grading: null,
            user_answer: null,
            user_answer_files: [],
            public_spec: PUBLIC_SPEC,
            model_solution_spec: null,
          },
        }),
      )
      expect(result.current.state?.view_type).toBe("view-submission")

      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], PUBLIC_SPEC)))

      await waitFor(() => expect(result.current.archiveError).toBe("load"))
      expect(result.current.state).toBeNull()
    } finally {
      vi.unstubAllGlobals()
    }
  })
})

describe("useIframeProtocol model solution", () => {
  it("reports a model solution that cannot be read, and shows it after a retry", async () => {
    const solutionUrl = "http://files.example/solution.tar.zst"
    await serveArchive()
    const servedFetch = globalThis.fetch
    let solutionAvailable = false
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) =>
        String(input) === solutionUrl && !solutionAvailable
          ? Promise.resolve(new Response(null, { status: 500 }))
          : servedFetch(input, init),
      ),
    )
    try {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() =>
        host.postAndSettle({
          message: "set-state",
          view_type: "view-submission",
          exercise_task_id: TASK_ID,
          user_information: { pseudonymous_id: USER_ID, signed_in: true },
          data: {
            grading: null,
            user_answer: null,
            user_answer_files: [],
            public_spec: PUBLIC_SPEC,
            model_solution_spec: { type: "browser", solution_download_url: solutionUrl },
          },
        }),
      )
      await waitFor(() => expect(result.current.archiveError).toBe("model-solution"))

      solutionAvailable = true
      act(() => result.current.retryArchiveOperation())

      await waitFor(() => {
        const state = result.current.state
        expect(state?.view_type === "view-submission" && state.model_solution_files).toEqual({
          status: "read",
          files: [{ filepath: "src/main.py", contents: "print('submitted')\n" }],
        })
      })
      expect(result.current.archiveError).toBeNull()
    } finally {
      vi.unstubAllGlobals()
    }
  })
  it("ignores a model solution read that fails after the student went back to answering", async () => {
    const solutionUrl = "http://files.example/solution.tar.zst"
    await serveArchive()
    const servedFetch = globalThis.fetch
    let failSolution: (() => void) | undefined
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) =>
        String(input) === solutionUrl
          ? new Promise<Response>((resolve) => {
              failSolution = () => resolve(new Response(null, { status: 500 }))
            })
          : servedFetch(input, init),
      ),
    )
    try {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() =>
        host.postAndSettle({
          message: "set-state",
          view_type: "view-submission",
          exercise_task_id: TASK_ID,
          user_information: { pseudonymous_id: USER_ID, signed_in: true },
          data: {
            grading: null,
            user_answer: null,
            user_answer_files: [],
            public_spec: PUBLIC_SPEC,
            model_solution_spec: { type: "browser", solution_download_url: solutionUrl },
          },
        }),
      )
      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], PUBLIC_SPEC)))
      await waitFor(() => expect(result.current.state?.view_type).toBe("answer-exercise"))

      await act(async () => {
        failSolution?.()
        await new Promise((resolve) => {
          setTimeout(resolve, 0)
        })
      })

      expect(result.current.archiveError).toBeNull()
    } finally {
      vi.unstubAllGlobals()
    }
  })
})

/**
 * Serves an answer archive whose `src/main.py` is `submitted` for the previous submission, and
 * `stub` (the same by default) for the stub.
 */
async function serveArchive(stub = "print('submitted')\n") {
  const zstd = await Zstd.load()
  const pack = (contents: string) =>
    zstd.compress(
      tarStudentFiles("ex01", [
        { path: "src/main.py", contents: new TextEncoder().encode(contents) },
      ]),
    )
  const previousArchive = pack("print('submitted')\n")
  const stubArchive = pack(stub)
  const realFetch = globalThis.fetch
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (!url.startsWith("http://files.example/")) {
        return realFetch(input, init)
      }
      const archive = url === PUBLIC_SPEC.stub_download_url ? stubArchive : previousArchive
      return Promise.resolve(new Response(new Uint8Array(archive), { status: 200 }))
    }),
  )
}

const messagesOf = (host: { received: unknown[] }) =>
  host.received as { message: string; requestId?: string; files?: string[] }[]

const prepare = (host: ReturnType<typeof connectAsHost>, requestId: string) =>
  act(() => host.postAndSettle({ message: "prepare-answer", requestId }))

const replyTo = (host: ReturnType<typeof connectAsHost>, requestId: string) =>
  messagesOf(host).find((m) => m.message === "answer-prepared" && m.requestId === requestId)

describe("useIframeProtocol prepare-answer", () => {
  const BROWSER_SPEC: PublicSpec = {
    ...PUBLIC_SPEC,
    student_file_paths: ["src/main.py"],
    main_file: "src/main.py",
    archive_prefix: "ex01",
  }
  const EDITED = [{ filepath: "src/main.py", contents: "print('edited')\n" }]
  const UPLOADED_ID = "5b1f8d3e-2c4a-4e6b-8a7d-9c0e1f2a3b04"

  afterEach(() => {
    window.localStorage.clear()
    vi.unstubAllGlobals()
  })

  /** Opens the browser editor on the previous submission and waits until it is on screen. */
  async function openOnPreviousSubmission() {
    await serveArchive()
    const rendered = renderHook(() => useIframeProtocol())
    const host = connectAsHost()
    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], BROWSER_SPEC)))
    await waitFor(() =>
      expect(rendered.result.current.state).toMatchObject({
        uploaded_archive_id: PREVIOUS_ARCHIVE.id,
      }),
    )
    return { ...rendered, host }
  }

  it("replies at once, uploading nothing, while the answer is still the submission it opened", async () => {
    const { host } = await openOnPreviousSubmission()

    await prepare(host, "prepare-1")

    expect(replyTo(host, "prepare-1")).toEqual({
      message: "answer-prepared",
      requestId: "prepare-1",
      success: true,
    })
    expect(uploadRequests(host)).toEqual([])
  })

  it("uploads an edited answer once, and posts the answer naming it before replying", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))
    expect(uploadRequests(host)).toEqual([])

    await prepare(host, "prepare-1")
    await waitFor(() => expect(uploadRequests(host)).toHaveLength(1))
    const [upload] = uploadRequests(host)
    expect(upload?.files).toHaveLength(1)
    expect(replyTo(host, "prepare-1")).toBeUndefined()
    await act(() =>
      host.postAndSettle({
        message: "upload-result",
        requestId: upload?.requestId,
        success: true,
        files: [{ ...PREVIOUS_ARCHIVE, id: UPLOADED_ID }],
      }),
    )

    await waitFor(() => expect(replyTo(host, "prepare-1")).toMatchObject({ success: true }))
    const messages = messagesOf(host)
    const replyIndex = messages.findIndex((m) => m.message === "answer-prepared")
    expect(messages.slice(0, replyIndex).findLast((m) => m.message === "current-state")).toEqual(
      expect.objectContaining({ files: [UPLOADED_ID], valid: true }),
    )
    expect(result.current.state).toMatchObject({ uploaded_archive_id: UPLOADED_ID })

    await prepare(host, "prepare-2")
    expect(replyTo(host, "prepare-2")).toMatchObject({ success: true })
    expect(uploadRequests(host)).toHaveLength(1)
  })

  it("reports a failed upload, and uploads again on the next prepare", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))

    await prepare(host, "prepare-1")
    await waitFor(() => expect(uploadRequests(host)).toHaveLength(1))
    await act(() =>
      host.postAndSettle({
        message: "upload-result",
        requestId: uploadRequests(host)[0]?.requestId,
        success: false,
        error: "storage full",
      }),
    )

    await waitFor(() => expect(replyTo(host, "prepare-1")).toMatchObject({ success: false }))
    expect(messagesOf(host).some((m) => m.files?.includes(UPLOADED_ID))).toBe(false)
    expect(result.current.state).toMatchObject({ uploaded_archive_id: null })

    await prepare(host, "prepare-2")
    await waitFor(() => expect(uploadRequests(host)).toHaveLength(2))
  })

  it("reports a failed pack without uploading", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))
    vi.mocked(packAnswerArchive).mockRejectedValueOnce(new Error("pack failed"))

    await prepare(host, "prepare-1")

    await waitFor(() => expect(replyTo(host, "prepare-1")).toMatchObject({ success: false }))
    expect(uploadRequests(host)).toEqual([])
  })

  it("sends what was on screen when sending began, and keeps a later edit unsent", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))
    await prepare(host, "prepare-1")
    await waitFor(() => expect(uploadRequests(host)).toHaveLength(1))
    const later = [{ filepath: "src/main.py", contents: "print('later')\n" }]
    act(() => result.current.setAnswerFiles(later))

    await act(() =>
      host.postAndSettle({
        message: "upload-result",
        requestId: uploadRequests(host)[0]?.requestId,
        success: true,
        files: [{ ...PREVIOUS_ARCHIVE, id: UPLOADED_ID }],
      }),
    )

    await waitFor(() => expect(replyTo(host, "prepare-1")).toMatchObject({ success: true }))
    expect(result.current.state).toMatchObject({ editor_files: later, uploaded_archive_id: null })
    const messages = messagesOf(host)
    const replyIndex = messages.findIndex((m) => m.message === "answer-prepared")
    expect(messages[replyIndex - 1]).toMatchObject({ files: [UPLOADED_ID] })
    // Afterwards the parent learns the later edit is not uploaded, and is not left sending it.
    expect(messages[replyIndex + 1]).toMatchObject({ message: "current-state" })
    expect(messages[replyIndex + 1]?.files).toBeUndefined()
  })

  it("runs a second prepare after the first, uploading only what changed", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))

    await prepare(host, "prepare-1")
    await prepare(host, "prepare-2")
    await waitFor(() => expect(uploadRequests(host)).toHaveLength(1))
    expect(replyTo(host, "prepare-2")).toBeUndefined()
    await act(() =>
      host.postAndSettle({
        message: "upload-result",
        requestId: uploadRequests(host)[0]?.requestId,
        success: true,
        files: [{ ...PREVIOUS_ARCHIVE, id: UPLOADED_ID }],
      }),
    )

    await waitFor(() => expect(replyTo(host, "prepare-2")).toMatchObject({ success: true }))
    expect(replyTo(host, "prepare-1")).toMatchObject({ success: true })
    expect(uploadRequests(host)).toHaveLength(1)
  })

  it("ignores an upload result it did not ask for", async () => {
    const { result, host } = await openOnPreviousSubmission()
    act(() => result.current.setAnswerFiles(EDITED))

    await act(() =>
      host.postAndSettle({
        message: "upload-result",
        requestId: "not-asked",
        success: true,
        files: [{ ...PREVIOUS_ARCHIVE, id: UPLOADED_ID }],
      }),
    )

    expect(messagesOf(host).some((m) => m.files?.includes(UPLOADED_ID))).toBe(false)
    expect(result.current.state).toMatchObject({ uploaded_archive_id: null })
  })

  it("replies without uploading for a Visual Studio Code answer", async () => {
    renderHook(() => useIframeProtocol())
    const host = connectAsHost()
    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE])))

    await prepare(host, "prepare-1")

    expect(replyTo(host, "prepare-1")).toMatchObject({ success: true })
    expect(uploadRequests(host)).toEqual([])
  })
})

describe("useIframeProtocol drafts", () => {
  const BROWSER_SPEC: PublicSpec = {
    ...PUBLIC_SPEC,
    student_file_paths: ["src/main.py"],
    main_file: "src/main.py",
    archive_prefix: "ex01",
  }
  const KEY = draftKey(USER_ID, TASK_ID)
  const DRAFT = [{ filepath: "src/main.py", contents: "print('draft')\n" }]

  afterEach(() => {
    window.localStorage.clear()
    vi.unstubAllGlobals()
  })

  it("restores a draft edited from the submission the editor opens, without uploading it", async () => {
    await serveArchive()
    saveDraft(KEY, DRAFT, draftBasis(BROWSER_SPEC.checksum, PREVIOUS_ARCHIVE.id))
    const { result } = renderHook(() => useIframeProtocol())
    const host = connectAsHost()

    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], BROWSER_SPEC)))

    await waitFor(() =>
      expect(result.current.state).toMatchObject({
        editor_files: DRAFT,
        uploaded_archive_id: null,
      }),
    )
    expect(uploadRequests(host)).toEqual([])
  })

  it("saves an edit as a draft at once, uploading nothing", async () => {
    await serveArchive()
    const { result } = renderHook(() => useIframeProtocol())
    const host = connectAsHost()
    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], BROWSER_SPEC)))
    await waitFor(() =>
      expect(result.current.state).toMatchObject({ uploaded_archive_id: PREVIOUS_ARCHIVE.id }),
    )

    act(() => {
      result.current.setAnswerFiles(DRAFT)
    })

    expect(loadDraft(KEY)?.files).toEqual(DRAFT)
    expect(uploadRequests(host)).toEqual([])
  })

  it("keeps a reset to the stub after a submission as a draft", async () => {
    await serveArchive("# write your code here\n")
    const { result } = renderHook(() => useIframeProtocol())
    const host = connectAsHost()
    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], BROWSER_SPEC)))
    await waitFor(() =>
      expect(result.current.state).toMatchObject({ uploaded_archive_id: PREVIOUS_ARCHIVE.id }),
    )
    const stub = [{ filepath: "src/main.py", contents: "# write your code here\n" }]

    act(() => {
      result.current.setAnswerFiles(stub)
    })

    await waitFor(() => expect(loadDraft(KEY)?.files).toEqual(stub), { timeout: 3000 })
  })

  it("keeps a newer submission and forgets a draft edited from an older starting point", async () => {
    await serveArchive()
    saveDraft(KEY, DRAFT, draftBasis(BROWSER_SPEC.checksum, null))
    const { result } = renderHook(() => useIframeProtocol())
    const host = connectAsHost()

    await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE], BROWSER_SPEC)))

    await waitFor(() =>
      expect(result.current.state).toMatchObject({
        editor_files: [{ filepath: "src/main.py", contents: "print('submitted')\n" }],
        uploaded_archive_id: PREVIOUS_ARCHIVE.id,
      }),
    )
    expect(loadDraft(KEY)).toBeNull()
  })

  describe("createPaste", () => {
    it("asks the parent for a link, naming no answer, and resolves with it", async () => {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE])))

      const { link } = await askForLink(result)
      const request = sentRequest(host)
      expect(Object.keys(request ?? {}).toSorted()).toEqual(["message", "requestId"])

      await act(() =>
        host.postAndSettle({
          message: "paste-result",
          requestId: request?.requestId,
          success: true,
          url: "https://courses.example/shared-submissions/x",
          pasteId: "x",
        }),
      )
      await expect(link).resolves.toEqual({
        url: "https://courses.example/shared-submissions/x",
        pasteId: "x",
      })
    })

    it("rejects with the parent's reason and wait when the paste fails", async () => {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE])))

      const { link } = await askForLink(result)
      const rejection = expect(link).rejects.toMatchObject({
        message: "Too many pastes",
        retryAfterSeconds: 30,
      })
      await act(() =>
        host.postAndSettle({
          message: "paste-result",
          requestId: sentRequest(host)?.requestId,
          success: false,
          error: "Too many pastes",
          retryAfterSeconds: 30,
        }),
      )
      await rejection
    })

    it("asks the parent to remove a link and resolves once it has", async () => {
      const { result } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE])))

      let removal: Promise<void> | undefined
      await act(async () => {
        removal = result.current.removePaste("x")
        await new Promise<void>((resolve) => {
          setTimeout(resolve, 0)
        })
      })
      const request = sentRequest(host, "remove-paste")
      expect(request?.pasteId).toBe("x")
      await act(() =>
        host.postAndSettle({
          message: "remove-paste-result",
          requestId: request?.requestId,
          success: true,
        }),
      )
      await expect(removal).resolves.toBeUndefined()
    })

    it("gives up on a request when the iframe goes away", async () => {
      const { result, unmount } = renderHook(() => useIframeProtocol())
      const host = connectAsHost()
      await act(() => host.postAndSettle(setStateMessage([PREVIOUS_ARCHIVE])))

      const { link } = await askForLink(result)
      const rejection = expect(link).rejects.toBeInstanceOf(PasteError)
      unmount()
      await rejection
    })
  })
})
