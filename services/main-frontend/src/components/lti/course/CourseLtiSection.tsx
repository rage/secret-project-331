"use client"

import React from "react"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { COURSE_LTI_TAB_TITLE } from "@/components/lti/constants"
import { stackCss } from "@/components/lti/styles"

import CourseLineItems from "../line-items/CourseLineItems"
import CourseLinkScores from "./CourseLinkScores"
import CourseLtiEntrySection from "./CourseLtiEntrySection"

interface CourseLtiSectionProps {
  courseId: string
}

/** Everything about LTI on the course's manage page. */
const CourseLtiSection: React.FC<CourseLtiSectionProps> = ({ courseId }) => (
  <div className={stackCss}>
    <h1 className={pageTitleCss}>{COURSE_LTI_TAB_TITLE}</h1>
    <CourseLtiEntrySection courseId={courseId}>
      {(platforms) => (
        <>
          <CourseLinkScores courseId={courseId} platforms={platforms} />
          <CourseLineItems courseId={courseId} />
        </>
      )}
    </CourseLtiEntrySection>
  </div>
)

export default CourseLtiSection
