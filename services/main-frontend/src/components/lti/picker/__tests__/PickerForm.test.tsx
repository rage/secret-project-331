"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import { PickerForm } from "../PickerForm"

const renderForm = (exams: { title: string; is_published: boolean }[]) =>
  render(
    <PickerForm
      platformName="Moodle"
      acceptsMultiple
      maxItems={50}
      groups={[{ kind: "exam", items: exams.map((exam) => ({ ...exam, target: exam.title })) }]}
      courses={[
        {
          target: "course:1",
          title: "Course",
          versions: [{ course_id: "1", title: "Course", language_code: "en" }],
        },
      ]}
      openCourse={null}
      isOpeningCourse={false}
      isSubmitting={false}
      onOpenCourse={jest.fn()}
      onPick={jest.fn()}
    />,
  )

describe("PickerForm", () => {
  test("shows the course before the exams", () => {
    renderForm([{ title: "Exam", is_published: true }])
    const course = screen.getAllByText("picker-course")[0]
    const exam = screen.getByRole("checkbox", { name: "Exam" })
    expect(course?.compareDocumentPosition(exam)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
    expect(screen.queryByText("picker-publishes-exams-title")).not.toBeInTheDocument()
  })

  test("says once what adding an unpublished exam does", () => {
    renderForm([
      { title: "First", is_published: false },
      { title: "Second", is_published: false },
      { title: "Third", is_published: true },
    ])
    expect(screen.getAllByText("picker-publishes-exams-title")).toHaveLength(1)
    expect(screen.getAllByText("picker-not-published")).toHaveLength(2)
  })
})
