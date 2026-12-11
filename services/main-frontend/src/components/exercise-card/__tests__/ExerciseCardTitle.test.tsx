"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import ExerciseCardTitle from "../ExerciseCardTitle"

// react-i18next is mocked in tests/setup-jest.js, so t() returns the translation key.
describe("ExerciseCardTitle", () => {
  it("puts the number on the first line and the name on the second", () => {
    render(<ExerciseCardTitle name="Loops" number="3.2" />)
    const lines = Array.from(screen.getByRole("heading").children).map((line) => line.textContent)
    expect(lines).toEqual(["exercise-with-number", "Loops"])
  })

  it("keeps the plain label when the course numbers no exercises", () => {
    render(<ExerciseCardTitle name="Loops" number={null} />)
    const lines = Array.from(screen.getByRole("heading").children).map((line) => line.textContent)
    expect(lines).toEqual(["label-exercise:", "Loops"])
  })
})
