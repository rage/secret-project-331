"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import ExerciseBox from "@/shared-module/common/components/ExerciseList/ExerciseBox"

describe("ExerciseBox", () => {
  it.each(["3", "3.12", "117"])("shows the exercise number %s whole", (number) => {
    render(
      <ExerciseBox
        exerciseIndex={number}
        exerciseTitle="Loops"
        url="/org/uh-cs/courses/basics/chapter-3/loops#loops"
        scoreMaximum={1}
        userPoints={null}
      />,
    )
    expect(screen.getByText(number, { selector: "p" })).toBeInTheDocument()
  })
})
