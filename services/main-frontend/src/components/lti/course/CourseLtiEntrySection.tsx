"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import PlatformPublications from "@/components/lti/PlatformPublications"
import { stackCss } from "@/components/lti/styles"
import {
  getCourseLtiPublicationsOptions,
  publishCourseToLtiPlatformMutation,
  unpublishCourseFromLtiPlatformMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { CoursePublicationPlatform } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { ErrorNotice, QueryResult } from "@/shared-module/components"

import ReportMode from "./ReportMode"

interface CourseLtiEntrySectionProps {
  courseId: string
  /** Shown only once the platforms are, so that they do not push it down under the pointer. Gets none
   * if they cannot be loaded. */
  children?: (platforms: CoursePublicationPlatform[]) => React.ReactNode
}

/** Publishing to platforms, and what has been opened from them. */
const CourseLtiEntrySection: React.FC<CourseLtiEntrySectionProps> = ({ courseId, children }) => {
  const { t } = useTranslation(LTI_NS)
  const publications = useQuery(getCourseLtiPublicationsOptions({ path: { course_id: courseId } }))
  const refetch = async () => {
    await publications.refetch()
  }
  const publish = useToastMutationOptions(
    publishCourseToLtiPlatformMutation(),
    { notify: true, method: "PUT" },
    { onSuccess: refetch },
  )
  const unpublish = useToastMutationOptions(
    unpublishCourseFromLtiPlatformMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: refetch },
  )

  return (
    <QueryResult
      query={publications}
      contentClassName={stackCss}
      renderBlockingError={({ error, retry }) => (
        <>
          <ErrorNotice error={error} retry={retry} />
          {children?.([])}
        </>
      )}
    >
      {({ platforms, scores_per_minute, target }) => (
        <>
          <PlatformPublications
            title={t("publish-course-title")}
            description={t("publish-course-description")}
            emptyText={t("publish-course-no-platforms")}
            statusWithScores={t("publish-status-with-scores")}
            targetInstructions={t("publish-course-target-instructions")}
            unpublishDescription={(platform) =>
              t("publish-course-unpublish-description", { platform })
            }
            target={target}
            platforms={platforms}
            renderDetails={(platform) =>
              platform.grade_sync && (
                <ReportMode
                  courseId={courseId}
                  platform={platform}
                  scoresPerMinute={scores_per_minute}
                  onChange={refetch}
                />
              )
            }
            isPending={publish.isPending || unpublish.isPending}
            onPublish={(registrationId, gradeSync) =>
              publish.mutate({
                path: { course_id: courseId, registration_id: registrationId },
                body: { grade_sync: gradeSync },
              })
            }
            onUnpublish={(registrationId) =>
              unpublish.mutateAsync({
                path: { course_id: courseId, registration_id: registrationId },
              })
            }
          />
          {children?.(platforms)}
        </>
      )}
    </QueryResult>
  )
}

export default CourseLtiEntrySection
