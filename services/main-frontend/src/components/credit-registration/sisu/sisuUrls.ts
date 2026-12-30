import type { SisuDocumentKind, SisuVersionSummary } from "@/generated/api/types.generated"
import {
  creditRegistrationCourseRoute,
  creditRegistrationCoursesRoute,
} from "@/shared-module/common/utils/routes"

import { SISU_URL } from "../constants"

const SISU_ORIGIN = new URL(SISU_URL).origin
// Must match `KORI_URL` in headless-lms utils/src/services/sisu/kori.rs.
const KORI_API = `${SISU_ORIGIN}/kori/api`
const STUDIES_SERVICE_ORIGIN = "https://studies.helsinki.fi"

/** Every Sisu, Kori and Studies Service link opens in a new tab. */
export const EXTERNAL_TARGET = "_blank" as const
export const EXTERNAL_REL = "noopener noreferrer" as const

const segment = encodeURIComponent

/**
 * A course unit version in Sisu's staff view. The curriculum period segment is required and any of
 * the version's periods works, so `null` without one.
 */
export const sisuCourseUnitStaffUrl = (
  courseUnitId: string,
  curriculumPeriodId: string | null | undefined,
): string | null =>
  curriculumPeriodId
    ? `${SISU_ORIGIN}/staff/studies/staff/${segment(curriculumPeriodId)}/courseunit/${segment(courseUnitId)}/completionmethods`
    : null

/** A course unit version as students see it in Sisu. */
export const sisuCourseUnitStudentUrl = (courseUnitId: string): string =>
  `${SISU_ORIGIN}/student/courseunit/${segment(courseUnitId)}/brochure`

/** The version of a course unit that is valid today. */
export const currentSisuVersion = (
  versions: readonly SisuVersionSummary[],
): SisuVersionSummary | undefined => versions.find((version) => version.is_current)

/** A version's course unit links, as staff and as students see it. */
export const courseUnitVersionUrls = (
  version: SisuVersionSummary,
): { staffUrl: string | null; studentUrl: string } => ({
  staffUrl: sisuCourseUnitStaffUrl(version.id, version.first_curriculum_period_id),
  studentUrl: sisuCourseUnitStudentUrl(version.id),
})

/** A student's basic information in Sisu's staff view. */
export const sisuStudentStaffUrl = (sisuPersonId: string): string =>
  `${SISU_ORIGIN}/tutor/role/staff/student/${segment(sisuPersonId)}/basic/basic-info`

/** A realisation's enrolled students in Sisu's staff view. */
export const sisuRealisationStaffUrl = (realisationId: string): string =>
  `${SISU_ORIGIN}/teacher/role/staff/teaching/course-unit-realisations/view/${segment(realisationId)}/enrolment/enrolled`

/** Sisu's staff search for students by name or number. */
export const sisuStudentSearchUrl = (): string => `${SISU_ORIGIN}/tutor/role/staff/search/students`

// Only the forms confirmed to render; Swedish readers get the English page.
const STUDIES_SERVICE_REALISATION_PATHS: Record<string, string> = {
  fi: "kurssit/toteutus",
}
const STUDIES_SERVICE_REALISATION_PATH_DEFAULT = "courses/course-implementation"

/** A realisation's public page in the Studies Service, in the reader's language where it has one. */
export const studiesServiceRealisationUrl = (realisationId: string, language: string): string => {
  const path =
    STUDIES_SERVICE_REALISATION_PATHS[language.split("-")[0] ?? ""] ??
    STUDIES_SERVICE_REALISATION_PATH_DEFAULT
  return `${STUDIES_SERVICE_ORIGIN}/${path}/${segment(realisationId)}`
}

/**
 * The public Kori JSON of a stored document. Open university products have no by-id endpoint, so
 * they get `null`.
 */
export const koriDocumentUrl = (kind: SisuDocumentKind, sisuId: string): string | null => {
  switch (kind) {
    case "course_unit":
      return `${KORI_API}/course-units/v1/${segment(sisuId)}`
    case "assessment_item":
      return `${KORI_API}/assessment-items?id=${segment(sisuId)}`
    case "course_unit_realisation":
      return `${KORI_API}/course-unit-realisations?id=${segment(sisuId)}`
    case "person":
      return `${KORI_API}/persons/v1/${segment(sisuId)}`
    case "organisation":
      return `${KORI_API}/organisations/${segment(sisuId)}`
    case "open_university_product":
      return null
  }
}

/**
 * The form of a course code that Sisu setups are stored and matched under; the same as the
 * backend's `course_code_match_key`.
 */
export const courseCodeMatchKey = (courseCode: string): string => courseCode.trim().toUpperCase()

/** The id of a course code's Sisu setup card on the admin course page. */
export const sisuSetupAnchorId = (courseCode: string): string =>
  `sisu-${courseCodeMatchKey(courseCode)}`

/** The id of one check's row in a course code's Sisu setup card. */
export const sisuCheckAnchorId = (courseCode: string, checkId: string): string =>
  `${sisuSetupAnchorId(courseCode)}-${checkId}`

/** The admin course page at a course code's Sisu setup card, or at one check's row in it. */
export const courseSisuSetupHref = (
  courseOrTargetId: string,
  courseCode: string,
  checkId?: string,
): string =>
  `${creditRegistrationCourseRoute(courseOrTargetId)}#${
    checkId ? sisuCheckAnchorId(courseCode, checkId) : sisuSetupAnchorId(courseCode)
  }`

/** The Courses tab query parameter that narrows it to codes with Sisu setup problems. */
export const SISU_PROBLEMS_PARAM = "sisu"
/** The `SISU_PROBLEMS_PARAM` value that turns the filter on. */
export const SISU_PROBLEMS_PARAM_VALUE = "problems"

/** The Courses tab showing only the codes with open Sisu setup problems. */
export const coursesWithSisuProblemsHref = (): string =>
  `${creditRegistrationCoursesRoute()}?${SISU_PROBLEMS_PARAM}=${SISU_PROBLEMS_PARAM_VALUE}`
