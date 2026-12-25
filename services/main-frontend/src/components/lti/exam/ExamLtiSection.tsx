"use client"

import React from "react"

import { stackCss } from "@/components/lti/styles"

import ExamLtiEntrySection from "./ExamLtiEntrySection"
import ExamLtiGradesSection from "./ExamLtiGradesSection"

interface ExamLtiSectionProps {
  examId: string
}

/** Everything about LTI on the exam's manage page. */
const ExamLtiSection: React.FC<ExamLtiSectionProps> = ({ examId }) => (
  <div className={stackCss}>
    <ExamLtiEntrySection examId={examId} />
    <ExamLtiGradesSection examId={examId} />
  </div>
)

export default ExamLtiSection
