import type { Locator, Page } from "@playwright/test"

/** Accessible names of the route tab strips, which are `navigation` landmarks. */
export const ROUTE_TABS = {
  course: "Manage course",
  courseOther: "Other",
  courseStudents: "Students",
  courseStats: "Statistics",
  courseCheaters: "Cheaters",
  courseFeedbackAndChangeRequests: "Feedback and change requests",
  courseFeedback: "Feedback",
  courseChangeRequests: "Change requests",
  creditRegistration: "Credit registration",
  userSettings: "User settings",
} as const

type RouteTabsName = (typeof ROUTE_TABS)[keyof typeof ROUTE_TABS]

/** The link of one tab in a route tab strip. A tab with a count has it in its name: "Feedback 6". */
export function routeTab(
  scope: Page | Locator,
  navigation: RouteTabsName,
  name: string | RegExp,
): Locator {
  return scope
    .getByRole("navigation", { name: navigation, exact: true })
    .getByRole("link", { name })
}
