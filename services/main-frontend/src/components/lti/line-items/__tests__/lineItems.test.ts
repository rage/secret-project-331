import type { TFunction } from "i18next"

import type { LtiCourseLineItem } from "@/generated/api/types.generated"

import { lineItemName } from "../lineItemName"
import { sentNumber } from "../sentNumber"

const texts: Record<string, string> = {
  "line-item-unnamed-exercise": "Unnamed ({{label}})",
  "line-item-removed-exercise": "{{name}}, removed",
}
const t = ((key: string, values: Record<string, string>) =>
  texts[key]?.replace(/{{(.*)}}/, (_, name) => values[name] ?? "")) as unknown as TFunction<"lti">

const lineItem: LtiCourseLineItem = {
  id: "line-item-1",
  link_title: "Label",
  score_maximum: 10,
  tool_name: "Simulator",
  exercise_id: "exercise-1",
  exercise_name: "Simulation",
  log_entry_count: 0,
}

test.each([
  [{}, "Simulation"],
  [{ exercise_name: "" }, "Unnamed (Label)"],
  [{ exercise_name: " " }, "Unnamed (Label)"],
  [{ exercise_id: null }, "Simulation, removed"],
  [{ exercise_id: null, exercise_name: "" }, "Unnamed (Label), removed"],
])("a line item with %j is named %s", (changes, name) => {
  expect(lineItemName(t, { ...lineItem, ...changes })).toBe(name)
})

test.each([
  [7.5, "7.5"],
  [-12_345, "-12,345"],
  [999_999_999, "999,999,999"],
  [1e9, "1E9"],
  [-1e300, "-1E300"],
  [Number.MAX_VALUE, "1.8E308"],
])("the sent number %d is shown as %s", (value, shown) => {
  expect(sentNumber(value, "en")).toBe(shown)
})
