"use client"

import { useQuery, useQueryClient } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import PlatformPublications from "@/components/lti/PlatformPublications"
import {
  getExamLtiPublicationsOptions,
  getExamLtiScoresOptions,
  publishExamToLtiPlatformMutation,
  unpublishExamFromLtiPlatformMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { ErrorNotice } from "@/shared-module/components"

interface ExamLtiEntrySectionProps {
  examId: string
}

/** Which platforms may open the exam. Hidden when there are none. */
const ExamLtiEntrySection: React.FC<ExamLtiEntrySectionProps> = ({ examId }) => {
  const { t } = useTranslation(LTI_NS)
  const publications = useQuery(getExamLtiPublicationsOptions({ path: { exam_id: examId } }))
  const queryClient = useQueryClient()
  // The links in the scores section say whether scores are sent, which depends on the publication.
  const refetch = () =>
    Promise.all([
      publications.refetch(),
      queryClient.invalidateQueries({
        queryKey: getExamLtiScoresOptions({ path: { exam_id: examId } }).queryKey,
      }),
    ])
  const publish = useToastMutationOptions(
    publishExamToLtiPlatformMutation(),
    { notify: true, method: "PUT" },
    { onSuccess: refetch },
  )
  const unpublish = useToastMutationOptions(
    unpublishExamFromLtiPlatformMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: refetch },
  )

  if (publications.isError) {
    return <ErrorNotice error={publications.error} />
  }
  if (!publications.data || publications.data.platforms.length === 0) {
    return null
  }
  const { platforms, target } = publications.data

  return (
    <PlatformPublications
      title={t("launch-exam-publications-title")}
      description={t("launch-exam-publications-description")}
      statusWithScores={t("launch-status-published-with-scores")}
      targetInstructions={t("launch-target-instructions")}
      unpublishDescription={(platform) => t("launch-unpublish-confirm-description", { platform })}
      target={target}
      platforms={platforms}
      isPending={publish.isPending || unpublish.isPending}
      onPublish={(registrationId, gradeSync) =>
        publish.mutate({
          path: { exam_id: examId, registration_id: registrationId },
          body: { grade_sync: gradeSync },
        })
      }
      onUnpublish={(registrationId) =>
        unpublish.mutateAsync({ path: { exam_id: examId, registration_id: registrationId } })
      }
    />
  )
}

export default ExamLtiEntrySection
