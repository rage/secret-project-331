"use client"

import { css, cx } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React, { useMemo } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import { LINK_QUIET } from "@/components/credit-registration/constants"
import { pageTitleCss } from "@/components/credit-registration/styles"
import AddEmailTemplateDialog from "@/components/email-templates/AddEmailTemplateDialog"
import { useLtiEnabled } from "@/components/lti/useLtiEnabled"
import { getEmailTemplatesOptions } from "@/generated/api/@tanstack/react-query.generated"
import { getCourse as getCourseFromApi } from "@/generated/api/sdk.generated"
import type { Course, EmailTemplate, EmailTemplateType } from "@/generated/api/types.generated"
import { zEmailTemplateType } from "@/generated/api/zod.generated"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { dateToString } from "@/shared-module/common/utils/time"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { ErrorNotice, Link, LoadingRegion, Table } from "@/shared-module/components"

const COLUMN_ID = {
  TEMPLATE_TYPE: "templateType",
  SUBJECT: "subject",
  LANGUAGE: "language",
  COURSE: "course",
  LAST_UPDATED: "lastUpdated",
  ACTIONS: "actions",
} as const

interface GroupedTemplates {
  templateType: EmailTemplateType
  global: EmailTemplate[]
  courseSpecific: {
    courseId: string
    courseName: string
    templates: EmailTemplate[]
  }[]
}

const ALL_TEMPLATE_TYPES = zEmailTemplateType.options
const LTI_TEMPLATE_TYPE: EmailTemplateType = "lti_failure_digest"

const EmailTemplatesList: React.FC = () => {
  const { t } = useTranslation()
  usePageTitle(t("email-templates-title"))

  const { isEnabled: isLtiEnabled } = useLtiEnabled()
  const templateTypes = useMemo(
    () => ALL_TEMPLATE_TYPES.filter((type) => isLtiEnabled || type !== LTI_TEMPLATE_TYPE),
    [isLtiEnabled],
  )

  const templatesQuery = useQuery({
    ...getEmailTemplatesOptions(),
  })

  const uniqueCourseIds = useMemo(() => {
    if (!templatesQuery.data) {
      return []
    }
    return Array.from(
      new Set(
        templatesQuery.data
          .map((template) => template.course_id)
          .filter((courseId): courseId is string => courseId !== null && courseId !== undefined),
      ),
    )
  }, [templatesQuery.data])

  const coursesQueries = useQuery({
    queryKey: ["courses", uniqueCourseIds],
    queryFn: async () => {
      const coursePromises = uniqueCourseIds.map((courseId) =>
        getCourseFromApi({
          path: {
            course_id: courseId,
          },
        }).then((course) => ({
          courseId,
          course,
        })),
      )
      const results = await Promise.allSettled(coursePromises)
      const fulfilled = results
        .filter(
          (result): result is PromiseFulfilledResult<{ courseId: string; course: Course }> =>
            result.status === "fulfilled",
        )
        .map((result) => result.value)
      return new Map(fulfilled.map(({ courseId, course }) => [courseId, course]))
    },
    enabled: uniqueCourseIds.length > 0 && templatesQuery.isSuccess,
  })

  const groupedTemplates = useMemo<GroupedTemplates[]>(() => {
    if (!templatesQuery.data) {
      return []
    }

    const templates = templatesQuery.data
    const courseMap = coursesQueries.data || new Map<string, Course>()

    return templateTypes.map((templateType) => {
      const typeTemplates = templates.filter((template) => template.template_type === templateType)

      const global = typeTemplates.filter((template) => !template.course_id)
      const courseSpecific = typeTemplates.filter(
        (template) => template.course_id !== null && template.course_id !== undefined,
      )

      const courseGroups = new Map<string, EmailTemplate[]>()
      courseSpecific.forEach((template) => {
        // oxlint-disable-next-line typescript/no-non-null-assertion -- filtered above to items with non-null course_id
        const courseId = template.course_id!
        if (!courseGroups.has(courseId)) {
          courseGroups.set(courseId, [])
        }
        // oxlint-disable-next-line typescript/no-non-null-assertion -- courseId key was just inserted above when absent
        courseGroups.get(courseId)!.push(template)
      })

      const courseSpecificGrouped = Array.from(courseGroups.entries())
        .map(([courseId, courseTemplates]) => {
          const course = courseMap.get(courseId)
          return {
            courseId,
            courseName: course?.name || courseId,
            templates: courseTemplates,
          }
        })
        .toSorted((a, b) => a.courseName.localeCompare(b.courseName))

      return {
        templateType,
        global,
        courseSpecific: courseSpecificGrouped,
      }
    })
  }, [templatesQuery.data, coursesQueries.data, templateTypes])

  const getTemplateTypeLabel = React.useCallback(
    (type: EmailTemplateType): string => {
      switch (type) {
        case "reset_password_email":
          return t("email-template-type-reset-password-email")
        case "delete_user_email":
          return t("email-template-type-delete-user-email")
        case "confirm_email_code":
          return t("email-template-type-confirm-email-code")
        case "generic":
          return t("email-template-type-generic")
        case "credit_registration_account_linking":
          return t("email-template-type-credit-registration-account-linking")
        case "verify_email_address":
          return t("email-template-type-verify-email-address")
        case "verify_network":
          return t("email-template-type-verify-network")
        case "credit_registration_action_needed":
          return t("email-template-type-credit-registration-action-needed")
        case "credit_registration_registered":
          return t("email-template-type-credit-registration-registered")
        case "teacher_newsletter":
          return t("email-template-type-teacher-newsletter")
        case "lti_failure_digest":
          return t("email-template-type-lti-failure-digest")
        case "course_designer_weekly_digest":
          return t("email-template-type-course-designer-weekly-digest")
        case "credit_registration_not_enrolled":
          return t("email-template-type-credit-registration-not-enrolled")
        case "credit_registration_wrong_course":
          return t("email-template-type-credit-registration-wrong-course")
        case "credit_registration_old_account_sisu_address":
          return t("email-template-type-credit-registration-old-account-sisu-address")
        case "credit_registration_old_account_holder_address":
          return t("email-template-type-credit-registration-old-account-holder-address")
        case "credit_registration_old_account_confirmed":
          return t("email-template-type-credit-registration-old-account-confirmed")
        case "credit_registration_old_account_unconfirmed":
          return t("email-template-type-credit-registration-old-account-unconfirmed")
        case "credit_registration_likely_ignoring_link_after_earlier_emails":
          return t(
            "email-template-type-credit-registration-likely-ignoring-link-after-earlier-emails",
          )
        case "credit_registration_likely_ignoring_notice_after_earlier_emails":
          return t(
            "email-template-type-credit-registration-likely-ignoring-notice-after-earlier-emails",
          )
        case "credit_registration_likely_ignoring_link_first_contact":
          return t("email-template-type-credit-registration-likely-ignoring-link-first-contact")
        case "credit_registration_likely_ignoring_notice_first_contact":
          return t("email-template-type-credit-registration-likely-ignoring-notice-first-contact")
        case "credit_registration_likely_ignoring_link_reminder":
          return t("email-template-type-credit-registration-likely-ignoring-link-reminder")
        case "credit_registration_likely_ignoring_notice_reminder":
          return t("email-template-type-credit-registration-likely-ignoring-notice-reminder")
      }
    },
    [t],
  )

  const templateTypeOptions = useMemo(
    () => templateTypes.map((value) => ({ value, label: getTemplateTypeLabel(value) })),
    [getTemplateTypeLabel, templateTypes],
  )

  const allTemplates = useMemo(() => {
    const templates: {
      template: EmailTemplate
      templateTypeLabel: string
      courseName: string | null
    }[] = []

    groupedTemplates.forEach((group) => {
      group.global.forEach((template) => {
        templates.push({
          template,
          templateTypeLabel: getTemplateTypeLabel(group.templateType),
          courseName: null,
        })
      })
      group.courseSpecific.forEach((courseGroup) => {
        courseGroup.templates.forEach((template) => {
          templates.push({
            template,
            templateTypeLabel: getTemplateTypeLabel(group.templateType),
            courseName: courseGroup.courseName,
          })
        })
      })
    })

    return templates
  }, [groupedTemplates, getTemplateTypeLabel])

  if (templatesQuery.isError) {
    return <ErrorNotice error={templatesQuery.error} />
  }

  if (templatesQuery.isLoading) {
    return <LoadingRegion />
  }

  if (coursesQueries.isLoading && uniqueCourseIds.length > 0) {
    return <LoadingRegion />
  }

  if (coursesQueries.isError) {
    return <ErrorNotice error={coursesQueries.error} />
  }

  return (
    <div
      className={css`
        max-width: 1400px;
      `}
    >
      <h1
        className={cx(
          pageTitleCss,
          css`
            margin-bottom: var(--space-4);
          `,
        )}
      >
        {t("email-templates-title")}
      </h1>

      <AddEmailTemplateDialog templateTypeOptions={templateTypeOptions} />

      <div
        className={css`
          margin-top: 1rem;
        `}
      >
        <Table
          caption={t("email-templates-title")}
          rows={allTemplates}
          rowKey={({ template }) => template.id}
          columns={[
            {
              id: COLUMN_ID.TEMPLATE_TYPE,
              header: t("label-template-type"),
              cell: ({ row }) => row.original.templateTypeLabel,
            },
            {
              id: COLUMN_ID.SUBJECT,
              header: t("label-email-subject"),
              cell: ({ row }) => row.original.template.subject || t("email-template-no-subject"),
            },
            {
              id: COLUMN_ID.LANGUAGE,
              header: t("label-language"),
              cell: ({ row }) =>
                row.original.template.language || t("email-template-language-default"),
            },
            {
              id: COLUMN_ID.COURSE,
              header: t("label-course") as string,
              cell: ({ row }) => row.original.courseName || t("email-templates-global"),
            },
            {
              id: COLUMN_ID.LAST_UPDATED,
              header: t("email-template-last-updated"),
              cell: ({ row }) => dateToString(row.original.template.updated_at),
            },
            {
              id: COLUMN_ID.ACTIONS,
              header: () => <VisuallyHidden>{t("label-actions")}</VisuallyHidden>,
              cell: ({
                row: {
                  original: { template },
                },
              }) => (
                <Link
                  href={`/cms/email-templates/${template.id}/edit`}
                  isCrossService
                  appearance={LINK_QUIET}
                >
                  {t("edit")}
                </Link>
              ),
            },
          ]}
        />
      </div>
    </div>
  )
}

export default withErrorBoundary(withSignedIn(EmailTemplatesList))
