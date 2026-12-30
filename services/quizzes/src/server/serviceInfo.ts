import basePath from "@/lib/basePath"
import { wrapRouteHandler } from "@/shared-module/common/errors/wrapRouteHandler"
import type { ExerciseServiceInfoApi } from "@/utils/exerciseServiceApi"

const SERVICE = "quizzes"

/** Endpoint metadata the host backend reads to discover this plugin (base-path-prefixed). */
export const handleServiceInfo = wrapRouteHandler(
  (): Response => {
    const prefix = basePath()
    const data: ExerciseServiceInfoApi = {
      service_name: "Quizzes",
      user_interface_iframe_path: `${prefix}/iframe`,
      grade_endpoint_path: `${prefix}/api/grade`,
      public_spec_endpoint_path: `${prefix}/api/public-spec`,
      model_solution_spec_endpoint_path: `${prefix}/api/model-solution`,
      csv_export_definitions_endpoint_path: `${prefix}/api/export-definitions`,
      csv_export_answers_endpoint_path: `${prefix}/api/export-answers`,
      // Graded in-process.
      submission_cost: 0.25,
    }
    return Response.json(data)
  },
  { service: SERVICE, operation: "GET /service-info" },
)
