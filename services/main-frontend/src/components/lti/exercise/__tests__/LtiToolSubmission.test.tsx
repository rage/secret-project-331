"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import type { ExerciseTaskGrading } from "@/generated/api/types.generated"

import LtiToolSubmission from "../LtiToolSubmission"

const grading = (overrides: Partial<ExerciseTaskGrading>) =>
  ({
    grading_progress: "FullyGraded",
    unscaled_score_given: 0,
    unscaled_score_maximum: 10,
    feedback_text: null,
    ...overrides,
  }) as ExerciseTaskGrading

describe("LtiToolSubmission", () => {
  it("shows the points, also zero, and the comment as plain text", () => {
    render(<LtiToolSubmission grading={grading({ feedback_text: "<i>Missing part 2</i>" })} />)

    expect(screen.getByText("exercise-points-from-tool")).toBeInTheDocument()
    expect(screen.getByText("exercise-comment-from-tool")).toBeInTheDocument()
    expect(screen.getByText("<i>Missing part 2</i>")).toBeInTheDocument()
  })

  it("leaves out what the tool did not send", () => {
    render(<LtiToolSubmission grading={null} />)

    expect(screen.getByText("exercise-graded-in-tool")).toBeInTheDocument()
    expect(screen.queryByText("exercise-points-from-tool")).not.toBeInTheDocument()
    expect(screen.queryByText("exercise-comment-from-tool")).not.toBeInTheDocument()
  })
})
