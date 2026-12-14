import { assertNotNullOrUndefined } from "./nullability"

interface PageRouteInfo {
  organization_slug?: string | null
  course_slug?: string | null
}

export function pageRoute(pageInfo: PageRouteInfo, urlPath: string): string {
  return `/org/${assertNotNullOrUndefined(pageInfo.organization_slug)}/courses/${assertNotNullOrUndefined(pageInfo.course_slug)}${urlPath}`
}

export function manageCourseRoute(courseId: string) {
  return `/manage/courses/${courseId}`
}

export function manageCourseOverviewRoute(courseId: string) {
  return `/manage/courses/${courseId}/overview`
}

export function manageCoursePagesRoute(courseId: string) {
  return `/manage/courses/${courseId}/pages`
}

/** Shows the course's research consent form as students see it, live from an open CMS editor. */
export function manageCourseResearchFormPreviewRoute(courseId: string) {
  return `/manage/research-forms/${courseId}/preview`
}

export function manageCourseModulesRoute(courseId: string) {
  return `/manage/courses/${courseId}/modules`
}

export function manageCourseFeedbackRoute(courseId: string) {
  return `/manage/courses/${courseId}/feedback`
}

export function manageCourseFeedbackFeedbackRoute(courseId: string, subtab?: string) {
  const base = `/manage/courses/${courseId}/feedback/feedback`
  return subtab ? `${base}/${subtab}` : base
}

export function manageCourseFeedbackChangeRequestsRoute(courseId: string, subtab?: string) {
  const base = `/manage/courses/${courseId}/feedback/change-requests`
  return subtab ? `${base}/${subtab}` : base
}

export function manageCourseExercisesRoute(courseId: string) {
  return `/manage/courses/${courseId}/exercises`
}

export function manageCourseInstancesRoute(courseId: string) {
  return `/manage/courses/${courseId}/course-instances`
}

export function manageCourseLanguageVersionsRoute(courseId: string) {
  return `/manage/courses/${courseId}/language-versions`
}

export function manageLanguageVersionsRoute(courseId?: string) {
  return courseId
    ? `/manage/language-versions?course=${encodeURIComponent(courseId)}`
    : "/manage/language-versions"
}

export function manageCreateCounterpartRoute(
  courseId: string,
  pageId: string,
  languageCode: string,
) {
  return `/manage/courses/${courseId}/pages/${pageId}/create-counterpart?language=${encodeURIComponent(languageCode)}`
}

export function manageCoursePermissionsRoute(courseId: string) {
  return `/manage/courses/${courseId}/permissions`
}

export function organizationFrontPageRoute(organizationSlug: string) {
  return `/org/${organizationSlug}`
}

export function loginRoute(returnTo: string, language?: string) {
  const langParam = language ? `&lang=${language}` : ""
  return `/login?return_to=${encodeURIComponent(returnTo)}${langParam}`
}

export function signUpRoute(returnTo: string, language?: string) {
  const langParam = language ? `&lang=${language}` : ""
  return `/signup?return_to=${encodeURIComponent(returnTo)}${langParam}`
}

/** The page that emails a reset link; its "Log in" link returns to login with `returnTo`. */
export function resetPasswordRoute(returnTo: string) {
  return `/reset-password?return_to=${encodeURIComponent(returnTo)}`
}

export function manageExerciseServicesRoute() {
  return "/manage/exercise-services"
}

export function chatbotCommandCenterRoute() {
  return "/chatbot-command-center"
}

export function courseAuditingRoute() {
  return "/manage/course-auditing"
}

export function manageOrganizationRoute(organizationId: string) {
  return `/manage/organizations/${organizationId}`
}

export function searchUsersRoute() {
  return "/manage/search-users"
}

export function globalPermissionsRoute() {
  return "/manage/permissions"
}

export function globalStatsRoute() {
  return "/stats"
}

export function domainStatsRoute() {
  return "/domain-stats"
}

export function certificateValidateRoute(certificateVerificationId: string) {
  return `/certificates/validate/${certificateVerificationId}`
}

export function courseStatsRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats`
}

export function manageCourseStatsOverviewRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/overview`
}

export function manageCourseStatsUserActivityRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/user-activity`
}

export function manageCourseStatsVisitorsRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/visitors`
}

export function manageCourseStatsAllLanguagesRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/all-languages`
}

export function manageCourseStatsCountryStatsRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/country-stats`
}

export function manageCourseStatsCourseInstancesRoute(courseId: string) {
  return `/manage/courses/${courseId}/stats/course-instances`
}

export function allOrganizationsRoute() {
  return "/organizations"
}

export function editCourseDefaultPeerOrSelfReviewConfigRoute(courseId: string) {
  return `/cms/courses/${courseId}/default-peer-review`
}

export function regradingsRoute() {
  return "/manage/regradings"
}

export function codeGiveawayRoute(codeGiveawayId: string) {
  return `/manage/code-giveaways/${codeGiveawayId}`
}

export function manageCourseStudentsRoute(courseId: string, subtab?: string) {
  const base = `/manage/courses/${courseId}/students`
  return subtab ? `${base}/${subtab}` : base
}

export function manageChatbotRoute(chatbotId: string) {
  return `/manage/chatbots/${chatbotId}`
}

export function courseChatbotSettingsRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/chatbot`
}

export function manageCourseAgentChangesetsRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/agent-changesets`
}

export function manageCourseAgentChangesetRoute(courseId: string, changesetId: string) {
  return `/manage/courses/${courseId}/other/agent-changesets/${changesetId}`
}

/** Opens a fresh preview of a page in an agent changeset; a link, so it can open in a new tab. */
export function agentChangesetPagePreviewRoute(changesetId: string, pageId: string) {
  return `/manage/agent-changesets/${changesetId}/preview/${pageId}`
}

export function manageCourseOtherReferencesRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/references`
}

export function manageCourseOtherGlossaryRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/glossary`
}

export function manageCourseOtherCheatersRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/cheaters`
}

export function manageCourseOtherCheatersSuspectedRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/cheaters/suspected`
}

export function manageCourseOtherCheatersConfirmedRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/cheaters/confirmed`
}

export function manageCourseOtherCheatersDismissedRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/cheaters/dismissed`
}

export function manageCourseOtherCodeGiveawaysRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/code-giveaways`
}

export function manageCourseOtherExerciseResetToolRoute(courseId: string) {
  return `/manage/courses/${courseId}/other/exercise-reset-tool`
}

export function courseExerciseResetToolRoute(courseId: string, userId: string) {
  return `/manage/courses/${courseId}/other/exercise-reset-tool?user_id=${userId}`
}

export function manageCourseByIdRoute(courseId: string) {
  return `/manage/courses/${courseId}`
}

export function navigateToCourseRoute(organizationSlug: string, courseSlug: string) {
  return `/org/${organizationSlug}/courses/${courseSlug}`
}

export function courseUserStatusSummaryRoute(courseId: string, userId: string) {
  return `/manage/courses/${courseId}/user-status-summary/${userId}`
}

export function exerciseSubmissionsRoute(exerciseId: string) {
  return `/manage/exercises/${exerciseId}/submissions`
}

export function submissionGradingRoute(submissionId: string) {
  return `/submissions/${submissionId}/grading/`
}

export function courseFrontPageRoute(organizationSlug: string, courseSlug: string) {
  return `/org/${organizationSlug}/courses/${courseSlug}`
}

export function courseFaqPageRoute(organizationSlug: string, courseSlug: string) {
  return `/org/${organizationSlug}/courses/${courseSlug}`
}

export function coursePageRoute(
  organizationSlug: string,
  courseSlug: string,
  relativePathWithSlash: string,
) {
  if (organizationSlug === null || organizationSlug === undefined || organizationSlug === "") {
    throw new Error("Cannot build course page route without an organization slug")
  }
  if (courseSlug === null || courseSlug === undefined || courseSlug === "") {
    throw new Error("Cannot build course page route without a course slug")
  }
  if (relativePathWithSlash === null || relativePathWithSlash === undefined) {
    throw new Error("Cannot build course page route without a relative path")
  }
  return `/org/${organizationSlug}/courses/${courseSlug}${relativePathWithSlash}`
}

export function coursePageSectionRoute(
  organizationSlug: string,
  courseSlug: string,
  relativePathWithSlash: string,
  anchor: string,
) {
  return `/org/${organizationSlug}/courses/${courseSlug}${relativePathWithSlash}#${anchor}`
}

export function accountDeletedRoute() {
  return "/account-deleted"
}

export function editPageRoute(pageId: string) {
  return `/cms/pages/${pageId}`
}

export function examRoute(organizationSlug: string, examId: string) {
  return `/org/${organizationSlug}/exams/${examId}`
}

export function manageExamRoute(examId: string) {
  return `/manage/exams/${examId}`
}

export function manageExamQuestionsRoute(examId: string) {
  return `/manage/exams/${examId}/questions`
}

export function manageCoursePlansListRoute() {
  return `/manage/course-plans`
}

export function manageCoursePlansSupportRoute() {
  return `/manage/course-plans/support`
}

export function manageCoursePlanRoute(planId: string) {
  return `/manage/course-plans/${planId}`
}

export function manageCoursePlanScheduleRoute(planId: string) {
  return `/manage/course-plans/${planId}/schedule`
}

export function manageCoursePlanWorkspaceRoute(planId: string) {
  return `/manage/course-plans/${planId}/workspace`
}

export function manageCoursePlanPermissionsRoute(planId: string) {
  return `/manage/course-plans/${planId}/permissions`
}

export function testExamRoute(organizationSlug: string, examId: string) {
  return `/org/${organizationSlug}/exams/testexam/${examId}`
}

export function manageUserRoute(userId: string) {
  return `/manage/users/${userId}`
}

export function manageRegradingRoute(regradingId: string) {
  return `/manage/regradings/${regradingId}`
}

export function exerciseAnswersRequiringAttentionRoute(exerciseId: string) {
  return `/manage/exercises/${exerciseId}/answers-requiring-attention`
}

export function exerciseExamSubmissionsRoute(exerciseId: string) {
  return `/manage/exercises/${exerciseId}/exam-submissions`
}

export function userSettingsRoute() {
  return "/user-settings/account"
}

export function profileStudiesRoute() {
  return "/profile/studies"
}

export function profileCreditRegistrationRoute() {
  return "/profile/credit-registration"
}

export function userSettingsStudentNumberRoute() {
  return "/user-settings/student-number"
}

export function userSettingsPermissionsRoute() {
  return "/user-settings/permissions"
}

export function completionRegistrationRoute(courseModuleId: string) {
  return `/completion-registration/${courseModuleId}`
}

/** Must match the backend's handoff redirect and the status link in its mails. */
export function moocfiCompletionRegistrationRoute(moocfiCourseId: string) {
  return `/completion-registration/mooc-fi/${moocfiCourseId}`
}

/** Must match the backend's `LINK_STUDENT_NUMBER_PATH`; a divergence breaks every mail already sent. */
export function linkStudentNumberRoute(token: string) {
  return `/link-student-number/${token}`
}

export function creditRegistrationOverviewRoute() {
  return "/manage/credit-registration/overview"
}

export function creditRegistrationRegistrationsRoute() {
  return "/manage/credit-registration/registrations"
}

export function creditRegistrationErrorsRoute() {
  return "/manage/credit-registration/errors"
}

export function creditRegistrationCoursesRoute() {
  return "/manage/credit-registration/courses"
}

/** One course's or mooc.fi target's registrations, linking emails and Sisu enrolments. */
export function creditRegistrationCourseRoute(courseOrTargetId: string) {
  return `/manage/credit-registration/courses/${courseOrTargetId}`
}

export function creditRegistrationLinkingRoute() {
  return "/manage/credit-registration/linking"
}

/** The Linking tab's searchable list of every linking email. */
export function creditRegistrationLinkingEmailsRoute() {
  return "/manage/credit-registration/linking/emails"
}

export function creditRegistrationSystemRoute() {
  return "/manage/credit-registration/system"
}

/** The System page's API log with one call's full bodies open, every registration it carried. */
export function creditRegistrationSuotarApiCallRoute(suotarApiCallId: string) {
  return `/manage/credit-registration/system?suotar_api_call_id=${encodeURIComponent(suotarApiCallId)}`
}

export function creditRegistrationEnrolmentChecksRoute() {
  return "/manage/credit-registration/enrolment-checks"
}

export function creditRegistrationAuditRoute() {
  return "/manage/credit-registration/audit"
}

export function creditRegistrationItemRoute(creditRegistrationId: string) {
  return `/manage/credit-registration/registrations/${creditRegistrationId}`
}
