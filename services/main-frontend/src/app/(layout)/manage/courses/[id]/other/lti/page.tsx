"use client"

import { useParams } from "next/navigation"
import React from "react"

import CourseLtiSection from "@/components/lti/course/CourseLtiSection"
import { withLtiEnabled } from "@/components/lti/LtiGate"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"

const CourseLtiPage: React.FC = () => {
  const { id } = useParams<{ id: string }>()
  return <CourseLtiSection courseId={id} />
}

export default withErrorBoundary(withLtiEnabled(withSignedIn(CourseLtiPage)))
