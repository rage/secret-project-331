"use client"

import { cx } from "@emotion/css"
import { useParams } from "next/navigation"
import React, { useMemo, useState } from "react"
import { useTranslation } from "react-i18next"

import { useRegisterBreadcrumbs } from "@/components/breadcrumbs/useRegisterBreadcrumbs"
import {
  useAccountLinkingEmails,
  useAdminCreditRegistrations,
  useCreditRegistrationCourseSummary,
} from "@/components/credit-registration/admin/adminCreditRegistrationHooks"
import CourseEnroleesDialog from "@/components/credit-registration/admin/CourseEnroleesDialog"
import LinkingEmailsTable from "@/components/credit-registration/admin/LinkingEmailsTable"
import {
  RegistrationStatusCell,
  RegistrationStudentNumberCell,
} from "@/components/credit-registration/admin/RegistrationListCells"
import { registrationsListHref } from "@/components/credit-registration/admin/registrationsListUrl"
import StudentCell, {
  STUDENT_COLUMN_MIN_WIDTH,
} from "@/components/credit-registration/admin/StudentCell"
import { COLUMN_ID } from "@/components/credit-registration/columnIds"
import {
  ADMIN_PAGE_SIZE_OPTIONS,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  QUIET_REFRESH,
  TABLE_STACK,
  TITLE_ORDER,
} from "@/components/credit-registration/constants"
import {
  SisuCodeCards,
  SisuCodesTable,
  useCourseSisuCodes,
} from "@/components/credit-registration/sisu/CourseSisuSetup"
import {
  noteCss,
  pageTitleCss,
  proseCss,
  rowCss,
  sectionCardsCss,
  sectionCss,
  sectionHeaderCss,
  spacedRowCss,
} from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import type { AdminCreditUnitCourseCode } from "@/generated/api/types.generated"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { joinTitleSegments } from "@/shared-module/common/utils/pageTitle"
import {
  creditRegistrationCoursesRoute,
  creditRegistrationItemRoute,
  manageCourseRoute,
} from "@/shared-module/common/utils/routes"
import {
  Button,
  Link,
  Pagination,
  QueryResult,
  SectionCard,
  Table,
} from "@/shared-module/components"

const ROWS_PER_PAGE = 25
const NO_UNITS: AdminCreditUnitCourseCode[] = []

/** The course's credit units that carry no course code; the codes are in the Sisu setup table. */
const CodelessUnitList: React.FC<{ units: AdminCreditUnitCourseCode[] }> = ({ units }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (units.length === 0) {
    return null
  }
  return (
    <ul className={cx(noteCss, proseCss)}>
      {units.map((unit) => (
        <li key={unit.credit_unit_id} className={rowCss}>
          {unit.course_module_name && <span>{unit.course_module_name}</span>}
          <span>{t("credit-registration-reason-missing-uh-course-code")}</span>
        </li>
      ))}
    </ul>
  )
}

const RegistrationsSection: React.FC<{ courseOrTargetId: string }> = ({ courseOrTargetId }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [page, setPage] = useState(1)
  const [limit, setLimit] = useState(ROWS_PER_PAGE)
  const registrationsQuery = useAdminCreditRegistrations(
    { course_id: courseOrTargetId, include_not_started: true, page, limit },
    { paused: true },
  )
  return (
    <SectionCard
      title={t("credit-registration-heading-registrations")}
      actions={
        <Link
          href={registrationsListHref({ courseId: courseOrTargetId, includeNotStarted: true })}
          prefetch={false}
        >
          {t("credit-registration-admin-open-in-registrations-tab")}
        </Link>
      }
    >
      <QueryResult
        query={registrationsQuery}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={sectionCss}
      >
        {(loaded) => (
          <>
            <Table
              caption={t("credit-registration-heading-registrations")}
              responsive={TABLE_STACK}
              rowKey={(row) => row.id}
              rows={loaded.data}
              emptyState={t("credit-registration-admin-no-matching-rows")}
              columns={[
                {
                  id: COLUMN_ID.student,
                  header: t("label-student"),
                  meta: { minWidth: STUDENT_COLUMN_MIN_WIDTH, grow: true },
                  cell: ({ row: { original: row } }) => (
                    <StudentCell row={row} href={creditRegistrationItemRoute(row.id)} />
                  ),
                },
                {
                  id: COLUMN_ID.studentNumber,
                  header: t("label-student-number"),
                  meta: { minWidth: "8rem", nowrap: true },
                  cell: ({ row: { original: row } }) => <RegistrationStudentNumberCell row={row} />,
                },
                {
                  id: COLUMN_ID.status,
                  header: t("label-status"),
                  meta: { minWidth: "10rem" },
                  cell: ({ row: { original: row } }) => <RegistrationStatusCell row={row} />,
                },
                {
                  id: COLUMN_ID.creditRegistrationInPhaseSince,
                  header: t("label-credit-registration-in-phase-since"),
                  meta: { minWidth: "9rem", nowrap: true },
                  cell: ({ row: { original: row } }) => (
                    <ZonedTimestamp at={row.phase_started_at} />
                  ),
                },
              ]}
            />
            <Pagination
              page={page}
              onPageChange={setPage}
              itemsPerPage={limit}
              onItemsPerPageChange={setLimit}
              totalPages={loaded.total_pages}
              totalItems={loaded.total_count}
              itemsPerPageOptions={ADMIN_PAGE_SIZE_OPTIONS}
            />
          </>
        )}
      </QueryResult>
    </SectionCard>
  )
}

const LinkingEmailsSection: React.FC<{ courseOrTargetId: string }> = ({ courseOrTargetId }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [page, setPage] = useState(1)
  const [limit, setLimit] = useState(ROWS_PER_PAGE)
  const emailsQuery = useAccountLinkingEmails({
    course_or_target_id: courseOrTargetId,
    page,
    limit,
  })
  return (
    <SectionCard title={t("credit-registration-tab-linking-emails")}>
      <QueryResult
        query={emailsQuery}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={sectionCss}
      >
        {(loaded) => (
          <>
            <LinkingEmailsTable
              rows={loaded.data}
              showsCourse={false}
              emptyState={t("credit-registration-admin-course-no-linking-emails")}
            />
            <Pagination
              page={page}
              onPageChange={setPage}
              itemsPerPage={limit}
              onItemsPerPageChange={setLimit}
              totalPages={loaded.total_pages}
              totalItems={loaded.total_count}
              itemsPerPageOptions={ADMIN_PAGE_SIZE_OPTIONS}
            />
          </>
        )}
      </QueryResult>
    </SectionCard>
  )
}

const SisuEnrolmentsSection: React.FC<{ courseOrTargetId: string; courseName: string }> = ({
  courseOrTargetId,
  courseName,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isOpen, setOpen] = useState(false)
  return (
    <SectionCard title={t("credit-registration-admin-course-enrolees-title")}>
      <div className={spacedRowCss}>
        <p className={proseCss}>{t("credit-registration-admin-course-enrolees-description")}</p>
        <Button variant={BUTTON_SECONDARY} size="medium" onClick={() => setOpen(true)}>
          {t("button-text-show-sisu-enrolments")}
        </Button>
      </div>
      <CourseEnroleesDialog
        isOpen={isOpen}
        onClose={() => setOpen(false)}
        courseOrTargetId={courseOrTargetId}
        courseName={courseName}
      />
    </SectionCard>
  )
}

/** One course's or mooc.fi target's course codes, registrations, linking emails and Sisu enrolments. */
const CreditRegistrationCoursePage: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const { courseOrTargetId } = useParams<{ courseOrTargetId: string }>()
  const summaryQuery = useCreditRegistrationCourseSummary(courseOrTargetId)
  const summary = summaryQuery.data
  const sisuCodes = useCourseSisuCodes(summary?.credit_units ?? NO_UNITS)
  const courseName = summary?.course_name ?? null

  usePageTitle(
    courseName && joinTitleSegments([courseName, t("credit-registration-tab-courses")]),
    {
      order: TITLE_ORDER,
    },
  )
  const crumbs = useMemo(
    () => [
      {
        isLoading: false as const,
        label: t("credit-registration-tab-courses"),
        href: creditRegistrationCoursesRoute(),
      },
      summaryQuery.isPending
        ? { isLoading: true as const }
        : {
            isLoading: false as const,
            label: courseName ?? t("credit-registration-admin-breadcrumb-course"),
          },
    ],
    [t, courseName, summaryQuery.isPending],
  )
  useRegisterBreadcrumbs({ key: "credit-registration-course", order: 40, crumbs })

  return (
    <div className={sectionCardsCss}>
      <QueryResult query={summaryQuery}>
        {(loaded) => (
          <div className={sectionHeaderCss}>
            <h1 className={pageTitleCss}>{loaded.course_name}</h1>
            {loaded.course_id && (
              <Link href={manageCourseRoute(loaded.course_id)} prefetch={false}>
                {t("credit-registration-admin-open-course-management")}
              </Link>
            )}
            {loaded.credit_units.length === 0 ? (
              <p className={noteCss}>{t("credit-registration-admin-course-no-credit-units")}</p>
            ) : (
              <>
                <SisuCodesTable entries={sisuCodes} />
                <CodelessUnitList
                  units={loaded.credit_units.filter((unit) => !unit.uh_course_code)}
                />
              </>
            )}
          </div>
        )}
      </QueryResult>
      <SisuCodeCards entries={sisuCodes} courseId={summary?.course_id} />
      {courseName !== null && (
        <SisuEnrolmentsSection courseOrTargetId={courseOrTargetId} courseName={courseName} />
      )}
      <RegistrationsSection courseOrTargetId={courseOrTargetId} />
      <LinkingEmailsSection courseOrTargetId={courseOrTargetId} />
    </div>
  )
}

export default CreditRegistrationCoursePage
