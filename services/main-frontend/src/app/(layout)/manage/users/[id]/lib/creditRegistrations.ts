import { type UseQueryResult, useQueries } from "@tanstack/react-query"
import { useMemo } from "react"

import {
  indexLiveRegistrations,
  REGISTRATIONS_BY_USER_IDS_QUERY_KEY,
} from "@/components/credit-registration/teacherCreditRegistrations"
import { getCourseCreditRegistrationsForUsers } from "@/generated/api/sdk.generated"
import type {
  CourseCreditRegistration,
  CourseEnrollmentInfo,
  StudentNumberVerificationMethod,
  TeacherLinkingEmailStatus,
  UserStudentNumber,
} from "@/generated/api/types.generated"
import type { ActionOnResource } from "@/shared-module/common/authApiTypes"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"

const VIEW_CREDIT_REGISTRATIONS = { type: "view_and_manage_credit_registrations" } as const

/** The student's registrations, and which courses the viewer is allowed to know anything about. */
export interface UserCreditRegistrations {
  /** The live registration shown per module, grouped by course; see `indexLiveRegistrations`. */
  byCourseId: Map<string, CourseCreditRegistration[]>
  /**
   * Courses whose registrations the viewer may read. A course outside this set must render nothing
   * registration-related: a registration carries the student's Sisu identity, which the permission
   * that opens this page does not by itself grant.
   */
  visibleCourseIds: Set<string>
  /** Visible courses whose registrations have loaded; until then nothing is known about them. */
  loadedCourseIds: Set<string>
  /** Why a visible course's registrations failed to load. */
  errorByCourseId: Map<string, unknown>
}

/** Module scope keeps the reference stable, which is what lets `useQueries` memoize the result. */
const groupLiveRegistrations = (
  results: UseQueryResult<CourseCreditRegistration[]>[],
): Map<string, CourseCreditRegistration[]> => {
  const byCourseId = new Map<string, CourseCreditRegistration[]>()
  for (const result of results) {
    for (const row of indexLiveRegistrations(result.data ?? []).values()) {
      const forCourse = byCourseId.get(row.course_id) ?? []
      forCourse.push(row)
      byCourseId.set(row.course_id, forCourse)
    }
  }
  return byCourseId
}

interface RegistrationQueries {
  byCourseId: Map<string, CourseCreditRegistration[]>
  /** In the order the queries were given. */
  outcomes: { isSuccess: boolean; error: unknown }[]
}

const combineRegistrationQueries = (
  results: UseQueryResult<CourseCreditRegistration[]>[],
): RegistrationQueries => ({
  byCourseId: groupLiveRegistrations(results),
  outcomes: results.map((result) => ({ isSuccess: result.isSuccess, error: result.error })),
})

/**
 * Every credit registration the student has across the courses they are enrolled in.
 *
 * Only courses the student has a module completion in are requested, since a registration exists
 * per completion — so an account enrolled in dozens of courses costs one request per completed
 * course rather than one per row, and the collapsed enrolment rows can carry a tally without
 * anyone expanding them.
 */
export const useUserCreditRegistrations = (
  userId: string,
  enrollments: CourseEnrollmentInfo[],
): UserCreditRegistrations => {
  const completedCourseIds = useMemo(
    () =>
      enrollments
        .filter((enrollment) => enrollment.course_module_completions.length > 0)
        .map((enrollment) => enrollment.course_id),
    [enrollments],
  )

  const authorizeRequests: ActionOnResource[] = useMemo(
    () =>
      completedCourseIds.map((id) => ({
        action: VIEW_CREDIT_REGISTRATIONS,
        resource: { type: "course", id },
      })),
    [completedCourseIds],
  )
  const permissions = useAuthorizeMultiple(authorizeRequests).data

  const visibleCourseIds = useMemo(
    () => new Set(completedCourseIds.filter((_, index) => permissions?.[index] === true)),
    [completedCourseIds, permissions],
  )

  const queriedCourseIds = useMemo(() => [...visibleCourseIds], [visibleCourseIds])
  const { byCourseId, outcomes } = useQueries({
    queries: queriedCourseIds.map((courseId) => ({
      // The key shape `useTeacherCreditRegistrations` builds, so the retry actions in the shared
      // details dialog — which invalidate `[prefix, courseId]` — refresh this page too.
      queryKey: [REGISTRATIONS_BY_USER_IDS_QUERY_KEY, courseId, [userId]],
      queryFn: () =>
        getCourseCreditRegistrationsForUsers({
          path: { course_id: courseId },
          body: { user_ids: [userId] },
        }),
    })),
    combine: combineRegistrationQueries,
  })

  return useMemo(() => {
    const loadedCourseIds = new Set<string>()
    const errorByCourseId = new Map<string, unknown>()
    queriedCourseIds.forEach((courseId, index) => {
      const outcome = outcomes[index]
      if (outcome?.isSuccess) {
        loadedCourseIds.add(courseId)
      } else if (outcome?.error) {
        errorByCourseId.set(courseId, outcome.error)
      }
    })
    return { byCourseId, visibleCourseIds, loadedCourseIds, errorByCourseId }
  }, [byCourseId, visibleCourseIds, queriedCourseIds, outcomes])
}

/**
 * One course's registrations keyed by module, or null when they are not known: the viewer may not
 * read them, or they have not loaded.
 */
export const registrationsByModuleId = (
  registrations: UserCreditRegistrations,
  courseId: string,
): Map<string, CourseCreditRegistration> | null => {
  if (!registrations.loadedCourseIds.has(courseId)) {
    return null
  }
  const rows = registrations.byCourseId.get(courseId) ?? []
  return new Map(rows.map((row) => [row.course_module_id, row]))
}

/** When the registration reached the status it shows. */
export const registrationStatusDate = (
  registration: Pick<CourseCreditRegistration, "registered_at" | "state_entered_at">,
): string => registration.registered_at ?? registration.state_entered_at

/** How a set of registrations stands, in the terms a collapsed row and the stat tiles count in. */
export interface CreditRegistrationTally {
  /** Registrations that exist at all — the denominator of "n of m registered". */
  total: number
  registered: number
  failed: number
}

export const tallyRegistrations = (
  rows: Iterable<CourseCreditRegistration>,
): CreditRegistrationTally => {
  const tally: CreditRegistrationTally = { total: 0, registered: 0, failed: 0 }
  for (const row of rows) {
    tally.total += 1
    if (row.student_facing_status === "registered") {
      tally.registered += 1
    } else if (row.student_facing_status === "failed") {
      tally.failed += 1
    }
  }
  return tally
}

/** The Sisu identity the student's credits are being registered under, as far as this page knows. */
export interface StudentNumberState {
  /** Null until a number is confirmed; the credits wait in the pipeline until then. */
  studentNumber: string | null
  /** The link an admin can unlink; null when the number is known only from a registration. */
  verifiedStudentNumberId: string | null
  verifiedVia: StudentNumberVerificationMethod | null
  /** Our own send status for the account linking email, present only while nothing is linked. */
  linkingEmail: TeacherLinkingEmailStatus | null
}

/**
 * The student number to show in the identity header, or null when there is nothing to show.
 *
 * `linkedStudentNumbers` is the `useStudentNumbers` result for this user: once it has loaded, the
 * account's own link decides, so an account without registrations still shows "Not linked". While
 * it is null (loading, or a viewer without the global permission), only the registrations the viewer
 * may read are consulted, where a confirmed number is the same on every registration.
 */
export const studentNumberFrom = (
  registrations: UserCreditRegistrations,
  linkedStudentNumbers: Map<string, UserStudentNumber> | null,
  userId: string,
): StudentNumberState | null => {
  const rows = [...registrations.byCourseId.values()].flat()
  const linkingEmail = rows.find((row) => row.linking_email)?.linking_email ?? null
  if (linkedStudentNumbers) {
    const link = linkedStudentNumbers.get(userId)
    return link
      ? {
          studentNumber: link.student_number,
          verifiedStudentNumberId: link.id,
          verifiedVia: link.verified_via,
          linkingEmail: null,
        }
      : { studentNumber: null, verifiedStudentNumberId: null, verifiedVia: null, linkingEmail }
  }
  if (rows.length === 0) {
    return null
  }
  const linked = rows.find((row) => row.student_number)
  if (linked?.student_number) {
    return {
      studentNumber: linked.student_number,
      verifiedStudentNumberId: null,
      verifiedVia: linked.student_number_verified_via ?? null,
      linkingEmail: null,
    }
  }
  return { studentNumber: null, verifiedStudentNumberId: null, verifiedVia: null, linkingEmail }
}
