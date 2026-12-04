"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import type { ExamEnrollmentData } from "@/generated/course-material-api/types.generated"
import { DialogProvider } from "@/shared-module/components"

import ExamStartBanner from "../ExamStartBanner"

const renderBanner = (examEnrollmentData: ExamEnrollmentData) =>
  render(
    <DialogProvider>
      <ExamStartBanner
        onStart={() => Promise.resolve()}
        examHasStarted
        examHasEnded={false}
        timeMinutes={60}
        examEnrollmentData={examEnrollmentData}
      />
    </DialogProvider>,
  )

describe("ExamStartBanner", () => {
  it("names the chapters whose requirement the student does not meet yet", () => {
    renderBanner({
      tag: "NotEnrolled",
      can_enroll: false,
      unmet_chapters: [
        { chapter_number: 3, name: "Loops" },
        { chapter_number: 5, name: "Lists" },
      ],
    })
    expect(
      screen.getByText("message-you-have-not-met-the-requirements-for-taking-this-exam"),
    ).toBeInTheDocument()
    expect(screen.getByText("exam-unmet-chapters")).toBeInTheDocument()
  })

  it("says nothing about chapters when none is missing", () => {
    renderBanner({ tag: "NotEnrolled", can_enroll: true, unmet_chapters: [] })
    expect(screen.queryByText("exam-unmet-chapters")).not.toBeInTheDocument()
  })
})
