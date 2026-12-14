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
import {
  ADMIN_PAGE_SIZE_OPTIONS,
  BUTTON_SECONDARY,
  CREDIT_REGISTRATION_NS,
  DENSITY_COMPACT,
  QUIET_REFRESH,
  TABLE_STACK,
  TITLE_ORDER,
} from "@/components/credit-registration/constants"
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
  Card,
  Button,
  Link,
  Pagination,
  QueryResult,
  Table,
  Row,
  Stack,
  codeValueCss,
  metaCss,
  pageTitleCss,
  proseCss,
  stackClassName,
} from "@/shared-module/components"

const ROWS_PER_PAGE = 25

/** The course's modules, or the mooc.fi target, each with its course code. */
const CreditUnitList: React.FC<{ units: AdminCreditUnitCourseCode[] }> = ({ units }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  if (units.length === 0) {
    return <p className={metaCss}>{t("credit-registration-admin-course-no-credit-units")}</p>
  }
  return (
    <ul className={cx(metaCss, proseCss)}>
      {units.map((unit) => (
        <Row as="li" key={unit.credit_unit_id}>
          {unit.course_module_name && <span>{unit.course_module_name}</span>}
          <span>
            {t("credit-registration-admin-course-code-label")}{" "}
            {unit.uh_course_code ? (
              <code className={codeValueCss}>{unit.uh_course_code}</code>
            ) : (
              t("credit-registration-reason-missing-uh-course-code")
            )}
          </span>
        </Row>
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
    <Card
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
        contentClassName={stackClassName()}
      >
        {(loaded) => (
          <>
            <Table
              caption={t("credit-registration-heading-registrations")}
              density={DENSITY_COMPACT}
              responsive={TABLE_STACK}
              rowKey={(row) => row.id}
              rows={loaded.data}
              emptyState={t("credit-registration-admin-no-matching-rows")}
              columns={[
                {
                  header: t("label-student"),
                  minWidth: STUDENT_COLUMN_MIN_WIDTH,
                  grow: true,
                  cell: (row) => (
                    <StudentCell row={row} href={creditRegistrationItemRoute(row.id)} />
                  ),
                },
                {
                  header: t("label-student-number"),
                  minWidth: "8rem",
                  nowrap: true,
                  cell: (row) => <RegistrationStudentNumberCell row={row} />,
                },
                {
                  header: t("label-status"),
                  minWidth: "10rem",
                  cell: (row) => <RegistrationStatusCell row={row} />,
                },
                {
                  header: t("label-credit-registration-in-phase-since"),
                  minWidth: "9rem",
                  nowrap: true,
                  cell: (row) => <ZonedTimestamp at={row.phase_started_at} />,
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
    </Card>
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
    <Card title={t("credit-registration-tab-linking-emails")}>
      <QueryResult
        query={emailsQuery}
        refreshIndicator={QUIET_REFRESH}
        contentClassName={stackClassName()}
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
    </Card>
  )
}

const SisuEnrolmentsSection: React.FC<{ courseOrTargetId: string; courseName: string }> = ({
  courseOrTargetId,
  courseName,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isOpen, setOpen] = useState(false)
  return (
    <Card title={t("credit-registration-admin-course-enrolees-title")}>
      <Row justify="between">
        <p className={proseCss}>{t("credit-registration-admin-course-enrolees-description")}</p>
        <Button variant={BUTTON_SECONDARY} size="medium" onClick={() => setOpen(true)}>
          {t("button-text-show-sisu-enrolments")}
        </Button>
      </Row>
      <CourseEnroleesDialog
        isOpen={isOpen}
        onClose={() => setOpen(false)}
        courseOrTargetId={courseOrTargetId}
        courseName={courseName}
      />
    </Card>
  )
}

/** One course's or mooc.fi target's course codes, registrations, linking emails and Sisu enrolments. */
const CreditRegistrationCoursePage: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const { courseOrTargetId } = useParams<{ courseOrTargetId: string }>()
  const summaryQuery = useCreditRegistrationCourseSummary(courseOrTargetId)
  const summary = summaryQuery.data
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
    <Stack gap="2xl">
      <QueryResult query={summaryQuery}>
        {(loaded) => (
          <Stack gap="xs">
            <h1 className={pageTitleCss}>{loaded.course_name}</h1>
            {loaded.course_id && (
              <Link href={manageCourseRoute(loaded.course_id)} prefetch={false}>
                {t("credit-registration-admin-open-course-management")}
              </Link>
            )}
            <CreditUnitList units={loaded.credit_units} />
          </Stack>
        )}
      </QueryResult>
      {courseName !== null && (
        <SisuEnrolmentsSection courseOrTargetId={courseOrTargetId} courseName={courseName} />
      )}
      <RegistrationsSection courseOrTargetId={courseOrTargetId} />
      <LinkingEmailsSection courseOrTargetId={courseOrTargetId} />
    </Stack>
  )
}

export default CreditRegistrationCoursePage
