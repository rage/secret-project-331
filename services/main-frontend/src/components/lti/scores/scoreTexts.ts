import type {
  LtiLineItemProblem,
  LtiLineItemStatus,
  LtiScoreOverview,
} from "@/generated/api/types.generated"

const LINE_ITEM_PROBLEMS = {
  another_link: "grade-sync-line-item-refused",
  another_site: "grade-sync-line-item-refused",
  no_owner: "grade-sync-line-item-no-owner",
  no_scope: "grade-sync-line-item-no-scope",
  gone: "grade-sync-line-item-gone",
} as const satisfies Record<LtiLineItemProblem, string>

interface LineItemState {
  line_item: LtiLineItemStatus
  line_item_problem?: LtiLineItemProblem | null
}

/** What staff should know about the grade column of a link whose scores are sent. */
export const lineItemText = ({ line_item, line_item_problem }: LineItemState) => {
  switch (line_item) {
    case "missing":
      return "grade-sync-no-line-item"
    case "named":
      return line_item_problem
        ? LINE_ITEM_PROBLEMS[line_item_problem]
        : "grade-sync-line-item-waiting"
    case "confirmed":
      // Scores go to the confirmed one.
      return line_item_problem ? "grade-sync-line-item-another" : null
  }
}

type Failure = Pick<LtiScoreOverview, "last_error" | "last_http_status">

/** Why the last request with a score failed, or `null` if none did. */
export const failureText = ({ last_error, last_http_status }: Failure, isLearner: boolean) => {
  if (!last_error) {
    return null
  }
  if (!last_http_status) {
    return "score-failure-no-answer"
  }
  if (last_http_status >= 500) {
    return "score-failure-platform"
  }
  if (!isLearner) {
    return "score-failure-not-learner"
  }
  switch (last_http_status) {
    case 400:
      return "score-failure-not-enrolled"
    case 401:
    case 403:
      return "score-failure-access"
    case 404:
      return "grade-sync-line-item-gone"
    default:
      return "score-failure-refused"
  }
}
