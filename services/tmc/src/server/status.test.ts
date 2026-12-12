import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { sandboxResultsHandlers } from "./sandboxResults"
import { handleServiceInfo } from "./serviceInfo"
import { handleStatusUp } from "./status"
import { handleTestrun } from "./testrun"
import { testRuns } from "./testRuns"

beforeEach(() => {
  vi.stubEnv("TMC_GRADING_SANDBOX", "pod")
})

afterEach(() => {
  vi.unstubAllEnvs()
})

describe("GET /api/status/up", () => {
  it("returns true", async () => {
    const res = await handleStatusUp()
    expect(res.status).toBe(200)
    expect(await res.json()).toBe(true)
  })
})

describe("GET /api/service-info", () => {
  it("returns the plugin endpoints prefixed with the base path", async () => {
    const res = await handleServiceInfo()
    expect(res.status).toBe(200)
    const info = await res.json()
    expect(info.service_name).toBe("TMC")
    expect(info.user_interface_iframe_path.endsWith("/iframe")).toBe(true)
    expect(info.grade_endpoint_path.endsWith("/api/grade")).toBe(true)
    expect(info.public_spec_endpoint_path.endsWith("/api/public-spec")).toBe(true)
    expect(info.model_solution_spec_endpoint_path.endsWith("/api/model-solution")).toBe(true)
    expect(info.private_spec_schema_endpoint_path.endsWith("/api/private-spec-schema")).toBe(true)
    expect(info.answer_archive_endpoint_path.endsWith("/api/answer-archive")).toBe(true)
    // Declaring this is what makes tmc visible to the exercise-services client API.
    expect(info.supports_native_client).toBe(true)
    // Answers are uploaded project archives, which is what makes the answer-file export meaningful.
    expect(info.produces_file_answers).toBe(true)
  })
})

describe("GET /api/testrun", () => {
  it("rejects a request without an id", async () => {
    const res = await handleTestrun(new Request("http://localhost/api/testrun"))
    expect(res.status).toBe(400)
  })

  it("returns a stored run result by id", async () => {
    testRuns.set("test-id", { status: "PASSED", testResults: [], logs: {} })
    const res = await handleTestrun(new Request("http://localhost/api/testrun?id=test-id"))
    expect(res.status).toBe(200)
    expect(await res.json()).toEqual({ status: "PASSED", testResults: [], logs: {} })
  })
})

describe("/api/sandbox-results", () => {
  it("returns 404 for every method when grading on pods", async () => {
    for (const handler of Object.values(sandboxResultsHandlers)) {
      const res = await handler(
        new Request("http://localhost/api/sandbox-results", { method: "POST", body: "{}" }),
      )
      expect(res.status).toBe(404)
    }
  })
})
