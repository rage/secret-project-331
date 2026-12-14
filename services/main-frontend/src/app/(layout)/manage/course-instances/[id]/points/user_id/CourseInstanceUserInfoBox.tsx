"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import DeletedUserNotice from "@/components/DeletedUserNotice"
import useCourseInstancesQuery from "@/hooks/useCourseInstancesQuery"
import { useCourseQuery } from "@/hooks/useCourseQuery"
import { extractUserDetail, isUserDetailsNotFound, useUserDetails } from "@/hooks/useUserDetails"
import { narrowContainerWidthRem } from "@/shared-module/common/styles/constants"
import { Card, DescriptionList } from "@/shared-module/components"

/** The width and centering the surrounding narrow column uses. */
const cardCss = css`
  max-width: ${narrowContainerWidthRem}rem;
  margin: 0 auto var(--space-5);
`

interface CourseInstanceUserInfoBoxProps {
  courseId: string
  courseInstanceId?: string
  userId: string
}

const CourseInstanceUserInfoBox: React.FC<CourseInstanceUserInfoBoxProps> = ({
  courseId,
  courseInstanceId,
  userId,
}) => {
  const { t } = useTranslation()
  const courseQuery = useCourseQuery(courseId)
  const courseInstancesQuery = useCourseInstancesQuery(courseId)
  const userDetailsQuery = useUserDetails([courseId], userId)
  const userDetails = extractUserDetail(userDetailsQuery.data)
  const userDetailsNotFound = isUserDetailsNotFound(userDetailsQuery.data)

  if (courseQuery.isError || courseInstancesQuery.isError || userDetailsQuery.isError) {
    return null
  }

  if (
    courseQuery.isLoading ||
    courseInstancesQuery.isLoading ||
    userDetailsQuery.isLoading ||
    !courseQuery.data ||
    !courseInstancesQuery.data ||
    !userDetailsQuery.data
  ) {
    return null
  }

  const resolvedCourseInstance = courseInstanceId
    ? courseInstancesQuery.data.find((instance) => instance.id === courseInstanceId)
    : undefined

  const items = [
    {
      label: t("label-course-name"),
      value: courseQuery.data.name,
    },
    ...(resolvedCourseInstance
      ? [
          {
            label: t("course-instance"),
            value: resolvedCourseInstance.name || t("default-instance"),
          },
        ]
      : []),
    ...(userDetails
      ? [
          {
            label: t("first-name"),
            value: userDetails.first_name,
          },
          {
            label: t("last-name"),
            value: userDetails.last_name,
          },
          {
            label: t("label-email"),
            value: userDetails.email,
          },
        ]
      : []),
  ]

  return (
    <>
      {userDetailsNotFound && <DeletedUserNotice userId={userId} />}
      <Card title={t("user-information")} headingLevel={3} className={cardCss}>
        <DescriptionList items={items} />
      </Card>
    </>
  )
}

export default CourseInstanceUserInfoBox
