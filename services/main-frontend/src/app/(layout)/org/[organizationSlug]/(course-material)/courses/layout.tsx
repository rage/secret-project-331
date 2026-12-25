"use client"

import { useQuery } from "@tanstack/react-query"
import { useAtomValue } from "jotai"
import React from "react"

import UnconnectedVisitNotice from "@/components/lti/course/UnconnectedVisitNotice"
import { getCourseMaterialCourseMetadataOptions } from "@/generated/course-material-api/@tanstack/react-query.generated"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { currentCourseIdAtom } from "@/state/course-material/selectors"

function CourseMaterialLayout({
  children,
  params,
}: {
  children: React.ReactNode
  params: Promise<Record<string, string | string[] | undefined>>
}) {
  // Suppress unused params warning
  void params

  const courseId = useAtomValue(currentCourseIdAtom)

  const metadataQuery = useQuery({
    ...getCourseMaterialCourseMetadataOptions({
      path: {
        course_id: courseId ?? "",
      },
    }),
    enabled: !!courseId,
    retry: false,
  })

  const jsonLd = {
    // oxlint-disable-next-line i18next/no-literal-string
    "@context": "https://schema.org",
    // oxlint-disable-next-line i18next/no-literal-string
    "@type": "Course",
    name: metadataQuery.data?.name,
    description: metadataQuery.data?.description,
    courseCode: metadataQuery.data?.course_code,
    coursePrerequisites: metadataQuery.data?.prerequisites,
    audience: metadataQuery.data?.audiences.map((audience) => ({
      // oxlint-disable-next-line i18next/no-literal-string
      "@type": "EducationalAudience",
      // oxlint-disable-next-line i18next/no-literal-string
      educationalRole: "student",
      audienceType: audience,
    })),
    numberOfCredits: metadataQuery.data?.ects_credits,
    publisher: {
      // oxlint-disable-next-line i18next/no-literal-string
      "@type": "Organization",
      // oxlint-disable-next-line i18next/no-literal-string
      name: metadataQuery.data?.organization_name || undefined,
      // oxlint-disable-next-line i18next/no-literal-string
    },
    inLanguage: {
      // oxlint-disable-next-line i18next/no-literal-string
      "@type": "Language",
      alternateName: metadataQuery.data?.language_code,
    },
    provider: {
      // oxlint-disable-next-line i18next/no-literal-string
      "@type": "Organization",
      // oxlint-disable-next-line i18next/no-literal-string
      name: "MOOC.fi",
      // oxlint-disable-next-line i18next/no-literal-string
      sameAs: "https://www.mooc.fi/",
    },
    hasCourseInstance: metadataQuery.data?.instances.map((instance) => ({
      // oxlint-disable-next-line i18next/no-literal-string
      "@type": "CourseInstance",
      name: instance.name,
      // oxlint-disable-next-line i18next/no-literal-string
      courseMode: ["MOOC", "online"],
      startDate: instance.starts_at,
      endDate: instance.ends_at,
    })),
  }
  return (
    <>
      {metadataQuery.data && (
        <section>
          <script
            type="application/ld+json"
            dangerouslySetInnerHTML={{
              __html: JSON.stringify(jsonLd).replaceAll("<", "\\u003c"),
            }}
          />
        </section>
      )}
      <UnconnectedVisitNotice />
      {children}
    </>
  )
}

export default withErrorBoundary(CourseMaterialLayout)
