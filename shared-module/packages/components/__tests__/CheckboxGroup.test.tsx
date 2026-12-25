"use client"

import { fireEvent, screen } from "@testing-library/react"
import { axe } from "jest-axe"

import { Checkbox } from "../src/components/Checkbox"
import { CheckboxGroup } from "../src/components/CheckboxGroup"
import { renderWithForm } from "./testUtils"

interface Fields {
  first: boolean
  second: boolean
}

const renderGroup = (errorMessage?: string) =>
  renderWithForm<Fields>(
    (control) => (
      <CheckboxGroup label="Exams" description="Choose any." errorMessage={errorMessage}>
        <Checkbox name="first" control={control} label="First" />
        <Checkbox name="second" control={control} label="Second" />
      </CheckboxGroup>
    ),
    { defaultValues: { first: false, second: false } },
  )

describe("CheckboxGroup", () => {
  test("names and describes the group, and leaves each checkbox a field of its own", () => {
    const { getValues } = renderGroup()
    expect(screen.getByRole("group", { name: "Exams" })).toHaveAccessibleDescription("Choose any.")
    fireEvent.click(screen.getByRole("checkbox", { name: "Second" }))
    expect(getValues()).toEqual({ first: false, second: true })
  })

  test("an error describes the group", async () => {
    const { container } = renderGroup("Choose at least one.")
    expect(screen.getByRole("group", { name: "Exams" })).toHaveAccessibleDescription(
      expect.stringContaining("Choose at least one."),
    )
    expect((await axe(container)).violations).toEqual([])
  })
})
