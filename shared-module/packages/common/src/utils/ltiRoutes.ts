export function manageLtiRoute() {
  return "/manage/lti"
}

/** The course's LTI page. */
export function manageCourseOtherLtiRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/lti`
}

// Entry from a platform

/** Must match the backend's `continue_redirect`. `code` is a launch's one-time code. */
export function ltiContinueRoute(code: string) {
  return `/lti/continue?code=${encodeURIComponent(code)}`
}

/** The code in a path made by `ltiContinueRoute`; `null` for any other path. */
export function ltiContinueCode(path: string): string | null {
  const url = new URL(path, "https://example.com")
  return url.pathname === "/lti/continue" ? url.searchParams.get("code") : null
}

/** Must match the backend's `PICKER_PAGE`. `code` is a one-time code. */
export function ltiDeepLinkRoute(code: string) {
  return `/lti/deep-link?code=${encodeURIComponent(code)}`
}

// Admin logs and account links

export function manageLtiLaunchesRoute() {
  return "/manage/lti/launches"
}

export function manageLtiUserLinksRoute() {
  return "/manage/lti/user-links"
}

/** The log of requests made to one platform. */
export function manageLtiServiceCallsRoute(registrationId: string) {
  return `/manage/lti/launches?view=service-calls&registration_id=${encodeURIComponent(registrationId)}`
}

// Registrations and external tools

export function manageLtiPlatformsRoute() {
  return "/manage/lti/platforms"
}

export function manageLtiToolsRoute() {
  return "/manage/lti/tools"
}

export function manageLtiNewPlatformRoute() {
  return "/manage/lti/platforms/new"
}

export function manageLtiPlatformRoute(platformId: string) {
  return `/manage/lti/platforms/${platformId}`
}

export function manageLtiNewToolRoute() {
  return "/manage/lti/tools/new"
}

export function manageLtiToolRoute(toolId: string) {
  return `/manage/lti/tools/${toolId}`
}
