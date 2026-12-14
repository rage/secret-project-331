import * as cp from "child_process"
import * as fs from "node:fs/promises"
import path from "node:path"
import * as readline from "readline"

import { temporaryDirectory, temporaryFile } from "tempy"
import kill from "tree-kill"

import type {
  Compression,
  ExercisePackagingConfiguration,
  OutputData,
  RepositoryExercise,
  RunResult,
} from "./cli"
import { isCliOutput } from "./cli.guard"

/** A failure tmc-langs-cli reported. */
export class LangsError extends Error {
  /** The cause chain, outermost first, as tmc-langs prints it ("Caused by: …"). */
  public readonly trace: string[]

  public constructor(message: string, trace: string[]) {
    super(message)
    this.name = "LangsError"
    this.trace = trace
  }

  /** The innermost cause, which names what actually went wrong. */
  public get rootCause(): string {
    const last = this.trace.at(-1)
    return last === undefined ? this.message : last.replace(/^Caused by: /, "")
  }
}

// oxlint-disable-next-line eslint/require-await -- async so sync throws surface as promise rejections
const execute = async (
  cmd: string,
  args: string[],
  log: (message: string, ...optionalParams: unknown[]) => void,
  signal?: AbortSignal,
): Promise<OutputData> => {
  signal?.throwIfAborted()
  const cliPath = "/app/tmc-langs-cli"
  const executableArgs = [cmd, ...args]
  log("executing", cliPath, executableArgs.join(" "))

  const cprocess = cp.spawn(cliPath, executableArgs, {
    env: {
      ...process.env,
      RUST_LOG: "debug,j4rs=error",
      RUST_BACKTRACE: "1",
    },
  })

  return new Promise<OutputData>((resolve, reject) => {
    const timeout = setTimeout(
      () => {
        kill(cprocess.pid as number)
        reject(new Error("Process didn't seem to finish or was taking a really long time."))
      },
      20 * 60 * 1000,
    )
    const onAbort = () => {
      clearTimeout(timeout)
      kill(cprocess.pid as number)
      reject(signal?.reason)
    }
    signal?.addEventListener("abort", onAbort, { once: true })

    // process events
    cprocess.on("error", (error) => {
      // something went wrong with the process, reject
      clearTimeout(timeout)
      signal?.removeEventListener("abort", onAbort)
      reject(error)
    })
    cprocess.on("close", (code) => {
      clearTimeout(timeout)
      signal?.removeEventListener("abort", onAbort)
      // A no-op when the output already settled the promise.
      reject(new Error(`tmc-langs-cli exited with code ${String(code)} without a result`))
    })

    // stdout/err events
    const rl = readline.createInterface({ input: cprocess.stdout })
    rl.on("line", (input) => {
      // received data from stdout
      try {
        const json = JSON.parse(input)
        if (isCliOutput(json)) {
          if (json["output-kind"] === "output-data") {
            const data = json.data
            if (data?.["output-data-kind"] === "error") {
              console.error("Error:", json.message)
              console.error("Trace:", data["output-data"].trace.join("\n"))
              reject(new LangsError(json.message, data["output-data"].trace))
            } else {
              // not an error
              resolve(json)
            }
          }
          switch (json["output-kind"]) {
            case "output-data":
              break
            case "status-update":
              console.log(json)
              break
            case "notification":
              console.error(json)
              break
            default:
          }
        } else {
          console.error("TMC-langs response didn't match expected type")
          console.error(json)
        }
      } catch (_e) {
        console.warn("Failed to parse TMC-langs output")
        console.debug(input)
      }
    })
    cprocess.stderr.on("data", (chunk) => {
      // log errors
      console.error(chunk.toString())
    })
  })
}

export const extractProject = async (
  archivePath: string,
  outputPath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
  compression: Compression = "zstd",
  naive = false,
  signal?: AbortSignal,
) => {
  await execute(
    "extract-project",
    [
      "--archive-path",
      archivePath,
      "--output-path",
      outputPath,
      "--compression",
      compression,
      ...(naive ? ["--naive"] : []),
    ],
    log,
    signal,
  )
}

export const compressProject = async (
  exercisePath: string,
  outputPath: string,
  compression: Compression = "zstd",
  naive = false,
  log: (message: string, ...optionalParams: unknown[]) => void,
  signal?: AbortSignal,
): Promise<string> => {
  const output = await execute(
    "compress-project",
    [
      "--exercise-path",
      exercisePath,
      "--output-path",
      outputPath,
      "--compression",
      compression,
      ...(naive ? ["--naive"] : []),
    ],
    log,
    signal,
  )
  if (output.data !== null && output.data["output-data-kind"] === "compressed-project-hash") {
    return output.data["output-data"]
  }
  throw new Error("Unexpected output data")
}

export const prepareSolution = async (
  exercisePath: string,
  outputPath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
) => {
  await execute(
    "prepare-solution",
    ["--exercise-path", exercisePath, "--output-path", outputPath],
    log,
  )
}

export const prepareStub = async (
  exercisePath: string,
  outputPath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
) => {
  await execute("prepare-stub", ["--exercise-path", exercisePath, "--output-path", outputPath], log)
}

/** Optional inputs of `prepareSubmission`. */
export interface PrepareSubmissionOptions {
  /**
   * Takes the exercise files from this archive instead of the clone, which then only supplies the
   * student file policy. Leaves out what only the clone has, such as hidden tests.
   */
  stubArchive?: { path: string; compression: Compression }
  outputFormat?: Compression
  signal?: AbortSignal
}

export const prepareSubmission = async (
  clonePath: string,
  outputPath: string,
  submissionPath: string,
  submissionCompression: Compression = "zstd",
  naive = false,
  log: (message: string, ...optionalParams: unknown[]) => void,
  options: PrepareSubmissionOptions = {},
): Promise<string> => {
  const { stubArchive, outputFormat = "zstd", signal } = options
  const output = await execute(
    "prepare-submission",
    [
      "--clone-path",
      clonePath,
      "--output-path",
      outputPath,
      "--output-format",
      outputFormat,
      ...(stubArchive
        ? ["--stub-archive-path", stubArchive.path, "--stub-compression", stubArchive.compression]
        : []),
      "--submission-path",
      submissionPath,
      "--submission-compression",
      submissionCompression,
      "--no-archive-prefix",
      ...(naive ? ["--extract-submission-naively"] : []),
    ],
    log,
    signal,
  )
  if (output.data !== null && output.data["output-data-kind"] === "submission-sandbox") {
    return output.data["output-data"]
  }
  throw new Error("Unexpected output data")
}

export const getExercisePackagingConfiguration = async (
  exercisePath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
): Promise<ExercisePackagingConfiguration> => {
  const config = await execute(
    "get-exercise-packaging-configuration",
    ["--exercise-path", exercisePath],
    log,
  )
  if (config.data?.["output-data-kind"] === "exercise-packaging-configuration") {
    return config.data["output-data"]
  }
  throw new Error("Unexpected data")
}

/** How long tmc-langs lets the exercise's tests run, its `.tmcproject.yml` and default applied. */
export const getTestsTimeoutMs = async (
  exercisePath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
): Promise<number> => {
  const { tests_timeout_ms } = await getExercisePackagingConfiguration(exercisePath, log)
  if (tests_timeout_ms === undefined) {
    throw new Error("tmc-langs did not report the exercise's tests timeout")
  }
  return tests_timeout_ms
}

/**
 * Finds the exercises of a course repository checkout and writes the root `.tmcproject.yml`, if
 * any, into each, merged under the exercise's own.
 */
export const prepareExerciseRepository = async (
  repositoryPath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
): Promise<RepositoryExercise[]> => {
  const output = await execute(
    "prepare-exercise-repository",
    ["--repository-path", repositoryPath],
    log,
  )
  if (output.data?.["output-data-kind"] === "repository-exercises") {
    return output.data["output-data"]
  }
  throw new Error("Unexpected data")
}

export const fastAvailablePoints = async (
  exercisePath: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
): Promise<string[]> => {
  const config = await execute("fast-available-points", ["--exercise-path", exercisePath], log)
  if (config.data?.["output-data-kind"] === "available-points") {
    return config.data["output-data"]
  }
  throw new Error("Unexpected data")
}

export const runBrowserTest = async (
  archive_url: string,
  filepath: string,
  filedata: string,
  log: (message: string, ...optionalParams: unknown[]) => void,
): Promise<RunResult | null> => {
  const archiveTempFile = temporaryFile()
  const archiveResponse = await fetch(archive_url)
  const archiveBuf = await archiveResponse.arrayBuffer()
  await fs.writeFile(archiveTempFile, Buffer.from(archiveBuf))

  const exerciseDir = temporaryDirectory()
  // todo check extract results
  await execute(
    "extract-project",
    ["--archive-path", archiveTempFile, "--output-path", exerciseDir],
    log,
  )
  // write user input
  await fs.writeFile(path.join(exerciseDir, filepath), filedata)

  const testResults = await execute("run-tests", ["--exercise-path", exerciseDir], log)
  if (testResults.data?.["output-data-kind"] === "test-result") {
    return testResults.data["output-data"]
  }
  return null
}
