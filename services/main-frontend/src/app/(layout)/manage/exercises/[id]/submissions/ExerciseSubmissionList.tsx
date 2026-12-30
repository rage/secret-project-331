"use client"

import { css } from "@emotion/css"
import { Link as LinkIcon } from "@vectopus/atlas-icons-react"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { ALIGN_CENTER } from "@/components/credit-registration/constants"
import type { ExerciseSlideSubmission, UserDetail } from "@/generated/api/types.generated"
import { formatUserName, useUserDetailsLookup } from "@/hooks/useUserDetails"
import { dateToString } from "@/shared-module/common/utils/time"
import { EmptyState, Link, Table } from "@/shared-module/components"

const COLUMN_ID = {
  LINK: "link",
  SUBMISSION_TIME: "submissionTime",
  FIRST_NAME: "firstName",
  LAST_NAME: "lastName",
  EMAIL: "email",
} as const

interface Props {
  exerciseSubmissions: ExerciseSlideSubmission[]
  courseId: string
}

const ExerciseSubmissionList: React.FC<React.PropsWithChildren<Props>> = ({
  exerciseSubmissions,
  courseId,
}) => {
  const { t } = useTranslation()

  const userIds = useMemo(
    () => exerciseSubmissions.map((submission) => submission.user_id),
    [exerciseSubmissions],
  )
  const userDetails = useUserDetailsLookup(courseId, userIds)

  if (exerciseSubmissions.length === 0) {
    return <EmptyState title={t("no-submissions")} />
  }

  const userOf = (submission: ExerciseSlideSubmission): UserDetail | undefined =>
    userDetails(submission.user_id)

  return (
    <Table
      caption={t("header-submissions")}
      className={css`
        margin: 1.5rem auto 2rem auto;
      `}
      rows={exerciseSubmissions}
      rowKey={(submission) => submission.id}
      columns={[
        {
          id: COLUMN_ID.LINK,
          header: t("label-link"),
          meta: { align: ALIGN_CENTER },
          cell: ({ row: { original: submission } }) => (
            <Link
              href={`/submissions/${submission.id}`}
              aria-label={t("view-submission-by", {
                name: formatUserName(userOf(submission)) || submission.user_id,
                time: dateToString(submission.created_at),
              })}
            >
              <LinkIcon
                aria-hidden
                size={20}
                className={css`
                  color: #868b93;
                `}
              />
            </Link>
          ),
        },
        {
          id: COLUMN_ID.SUBMISSION_TIME,
          header: t("label-submission-time"),
          cell: ({ row: { original: submission } }) => dateToString(submission.created_at),
        },
        {
          id: COLUMN_ID.FIRST_NAME,
          header: t("first-name"),
          cell: ({ row: { original: submission } }) => userOf(submission)?.first_name || "",
        },
        {
          id: COLUMN_ID.LAST_NAME,
          header: t("last-name"),
          cell: ({ row: { original: submission } }) => userOf(submission)?.last_name || "",
        },
        {
          id: COLUMN_ID.EMAIL,
          header: t("label-email"),
          // Falls back to the user ID while details are missing.
          cell: ({ row: { original: submission } }) =>
            userOf(submission)?.email || submission.user_id,
        },
      ]}
    />
  )
}

export default ExerciseSubmissionList
