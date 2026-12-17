"use client"

import { fireEvent, screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Button } from "../src/components/Button"
import { spinnerGlyphCss } from "../src/components/primitives/spinnerStyles"
import { pressEnter, pressSpace, renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

type Variant = "primary" | "secondary" | "tertiary" | "icon" | "danger"
type Size = "small" | "medium" | "large"

const buttonStyle = (name: string) => window.getComputedStyle(screen.getByRole("button", { name }))

describe("Button", () => {
  test("renders label and icon", () => {
    renderUi(
      <Button icon={<span data-testid="icon">★</span>} iconPosition="start">
        Save
      </Button>,
    )

    const button = screen.getByRole("button", { name: "Save" })
    expect(button).toBeInTheDocument()
    expect(screen.getByTestId("icon")).toBeInTheDocument()
  })

  test("loading state disables button and exposes accessibility metadata", () => {
    renderUi(
      <Button isLoading loadingLabel="Saving changes">
        Save
      </Button>,
    )

    const button = screen.getByRole("button", { name: "Save" })

    expect(button).toBeDisabled()
    expect(button).toHaveAttribute("aria-busy", "true")
    expect(button).toHaveAttribute("data-disabled-reason", "loading")

    const describedBy = button.getAttribute("aria-describedby")
    expect(typeof describedBy).toBe("string")
    expect(describedBy && describedBy.length > 0).toBe(true)

    const loadingText = screen.getByText("Saving changes")
    const loadingId = loadingText.getAttribute("id")
    expect(typeof loadingId).toBe("string")
    expect(loadingId && describedBy ? describedBy.split(" ").includes(loadingId) : false).toBe(true)
  })

  test("loading glyph is the shared spinnerGlyphCss ring, shown with no delay", () => {
    jest.useFakeTimers()
    try {
      renderUi(<Button isLoading>Save</Button>)

      const button = screen.getByRole("button", { name: "Save" })
      const glyph = button.querySelectorAll(`.${spinnerGlyphCss("sm", "current")}`)[0]

      expect(glyph).toBeInTheDocument()
      expect(glyph?.closest('[aria-hidden="true"]')).toBeInTheDocument()
    } finally {
      jest.useRealTimers()
    }
  })

  test("merges user aria-describedby with loading reason", () => {
    renderUi(
      <>
        <div id="hint">Hint</div>
        <Button aria-describedby="hint" isLoading loadingLabel="Saving changes">
          Save
        </Button>
      </>,
    )

    const button = screen.getByRole("button", { name: "Save" })

    const describedBy = button.getAttribute("aria-describedby")
    expect(typeof describedBy).toBe("string")
    expect(describedBy && describedBy.split(" ").includes("hint")).toBe(true)

    const loadingText = screen.getByText("Saving changes")
    const loadingId = loadingText.getAttribute("id")
    expect(typeof loadingId).toBe("string")
    expect(loadingId && describedBy ? describedBy.split(" ").includes(loadingId) : false).toBe(true)
  })

  test("disabled (non-loading) state sets disabled reason correctly", () => {
    renderUi(<Button disabled>Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    expect(button).toBeDisabled()
    expect(button).toHaveAttribute("data-disabled-reason", "disabled")
    expect(button).not.toHaveAttribute("aria-busy")
  })

  test("disabledReason keeps the button focusable, blocks presses and describes the reason", () => {
    const onPress = jest.fn()
    renderUi(
      <Button disabledReason="Finish the module first" onPress={onPress}>
        Register
      </Button>,
    )

    const button = screen.getByRole("button", { name: "Register" })
    expect(button).not.toBeDisabled()
    expect(button).toHaveAttribute("aria-disabled", "true")
    expect(button).toHaveAccessibleDescription("Finish the module first")
    button.focus()
    expect(button).toHaveFocus()
    pressEnter(button)
    fireEvent.click(button)
    expect(onPress).not.toHaveBeenCalled()
  })

  test("a disabled filled button turns gray instead of fading, but a loading one keeps its color", () => {
    renderUi(
      <>
        <Button disabled>Primary</Button>
        <Button variant="danger" disabledReason="Write a reason first">
          Danger
        </Button>
        <Button variant="tertiary" disabled>
          Tertiary
        </Button>
        <Button isLoading>Loading</Button>
      </>,
    )

    for (const name of ["Primary", "Danger"]) {
      expect(buttonStyle(name).background).toBe("var(--btn-disabled-surface)")
      expect(buttonStyle(name).color).toBe("var(--btn-disabled-fg)")
      expect(buttonStyle(name).opacity).toBe("1")
    }
    expect(buttonStyle("Tertiary").background).toBe("var(--btn-tertiary-bg)")
    expect(buttonStyle("Loading").background).toBe("var(--btn-primary-bg)")
  })

  test("disabledReasonDisplay beside shows the reason before the button and describes it", async () => {
    const onPress = jest.fn()
    const { container } = renderUi(
      <Button
        disabledReason="Check the box to continue."
        disabledReasonDisplay="beside"
        onPress={onPress}
      >
        Next
      </Button>,
    )

    const button = screen.getByRole("button", { name: "Next" })
    const reason = screen.getByText("Check the box to continue.")
    expect(button).toHaveAttribute("aria-disabled", "true")
    expect(button).toHaveAccessibleDescription("Check the box to continue.")
    expect(button).not.toContainElement(reason)
    expect(reason.nextElementSibling).toBe(button)
    expect(screen.getAllByText("Check the box to continue.")).toHaveLength(1)
    fireEvent.click(button)
    expect(onPress).not.toHaveBeenCalled()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("disabledReasonDisplay beside shows nothing extra once the button is enabled", () => {
    const { container } = renderUi(
      <Button disabledReason={undefined} disabledReasonDisplay="beside">
        Next
      </Button>,
    )
    expect(container.childElementCount).toBe(1)
    expect(screen.getByRole("button", { name: "Next" })).not.toHaveAttribute("aria-describedby")
  })

  test("fires both onPress and onClick handlers", () => {
    const onPress = jest.fn()
    const onClick = jest.fn()

    renderUi(
      <Button onPress={onPress} onClick={onClick}>
        Save
      </Button>,
    )

    fireEvent.click(screen.getByRole("button", { name: "Save" }))

    expect(onPress).toHaveBeenCalledTimes(1)
    expect(onClick).toHaveBeenCalledTimes(1)
  })

  test("preserves caller supplied className", () => {
    renderUi(<Button className="stack-item">Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    const classNames = button.getAttribute("class")?.split(" ").filter(Boolean) ?? []

    expect(button).toHaveClass("stack-item")
    expect(classNames.length).toBeGreaterThan(1)
  })

  test("keyboard: Enter triggers onPress", () => {
    const onPress = jest.fn()

    renderUi(<Button onPress={onPress}>Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    pressEnter(button)

    expect(onPress).toHaveBeenCalledTimes(1)
  })

  test("keyboard: Space triggers onPress", () => {
    const onPress = jest.fn()

    renderUi(<Button onPress={onPress}>Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    pressSpace(button)

    expect(onPress).toHaveBeenCalledTimes(1)
  })

  test("keyboard: Enter triggers onClick", () => {
    const onClick = jest.fn()

    renderUi(<Button onClick={onClick}>Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    pressEnter(button)

    expect(onClick).toHaveBeenCalledTimes(1)
  })

  test("keyboard: Space triggers onClick", () => {
    const onClick = jest.fn()

    renderUi(<Button onClick={onClick}>Save</Button>)

    const button = screen.getByRole("button", { name: "Save" })
    pressSpace(button)

    expect(onClick).toHaveBeenCalledTimes(1)
  })

  test("data-pressed reflects pointer press state", () => {
    renderUi(<Button>Save</Button>)
    const button = screen.getByRole("button", { name: "Save" })

    expect(button).toHaveAttribute("data-pressed", "false")

    fireEvent.keyDown(button, { key: " " })
    expect(button).toHaveAttribute("data-pressed", "true")

    fireEvent.keyUp(button, { key: " " })
    expect(button).toHaveAttribute("data-pressed", "false")
  })
})

describe("Button variants and sizes", () => {
  const variants: Variant[] = ["primary", "secondary", "tertiary", "icon", "danger"]
  const sizes: Size[] = ["small", "medium", "large"]

  test.each(variants)("variant renders without crashing: %s", (variant) => {
    renderUi(
      <Button variant={variant} size="medium">
        Label
      </Button>,
    )
    const button = screen.getByRole("button", { name: "Label" })
    expect(button).toBeInTheDocument()
    expect(button.getAttribute("class")).toBeTruthy()
  })

  test.each(sizes)("size renders without crashing: %s", (size) => {
    renderUi(
      <Button variant="primary" size={size}>
        Label
      </Button>,
    )
    const button = screen.getByRole("button", { name: "Label" })
    expect(button).toBeInTheDocument()
    expect(button.getAttribute("class")).toBeTruthy()
  })

  test("icon positions render in the correct order", () => {
    renderUi(
      <>
        <Button icon={<span data-testid="icon-start">★</span>} iconPosition="start">
          Label
        </Button>
        <Button icon={<span data-testid="icon-end">★</span>} iconPosition="end">
          Label
        </Button>
      </>,
    )

    const buttons = screen.getAllByRole("button", { name: "Label" })
    const startIcon = screen.getByTestId("icon-start")
    const endIcon = screen.getByTestId("icon-end")

    expect(buttons[0]?.firstChild).toContainElement(startIcon)
    expect(buttons[1]?.firstChild).toContainElement(endIcon)
  })

  test("icon variant supports icon-only button with aria-label", () => {
    renderUi(
      <Button variant="icon" size="small" aria-label="Remove item">
        <span data-testid="icon-only">✕</span>
      </Button>,
    )

    const button = screen.getByRole("button", { name: "Remove item" })
    expect(button).toBeInTheDocument()
    expect(button).toHaveAttribute("data-pressed", "false")
    expect(screen.getByTestId("icon-only")).toBeInTheDocument()
  })

  test("danger variant renders the crimson fill token with an accessible name", () => {
    renderUi(<Button variant="danger">Delete course</Button>)

    const button = screen.getByRole("button", { name: "Delete course" })
    expect(button).toBeInTheDocument()
    expect(getComputedStyle(button).background).toContain("var(--btn-danger-bg)")
  })

  test("danger variant darkens on press and drops the shared press translate", () => {
    renderUi(<Button variant="danger">Delete course</Button>)

    const button = screen.getByRole("button", { name: "Delete course" })
    fireEvent.keyDown(button, { key: " " })
    expect(button).toHaveAttribute("data-pressed", "true")
    expect(getComputedStyle(button).transform).toBe("none")
  })

  test.each(variants)("loading glyph renders for variant %s, including danger", (variant) => {
    renderUi(
      <Button variant={variant} isLoading>
        Label
      </Button>,
    )
    const button = screen.getByRole("button", { name: "Label" })
    expect(button.querySelectorAll(`.${spinnerGlyphCss("sm", "current")}`).length).toBe(1)
  })

  test.each(sizes)("loading glyph renders for size %s", (size) => {
    renderUi(
      <Button size={size} isLoading>
        Label
      </Button>,
    )
    const button = screen.getByRole("button", { name: "Label" })
    expect(button.querySelectorAll(`.${spinnerGlyphCss("sm", "current")}`).length).toBe(1)
  })
})

describe("Button link variant", () => {
  test("the quiet appearance stays a pressable button with no extra semantics", async () => {
    const onPress = jest.fn()
    const { container } = renderUi(
      <Button variant="link" appearance="quiet" onPress={onPress}>
        Show all 32 checks
      </Button>,
    )
    const button = screen.getByRole("button", { name: "Show all 32 checks" })
    pressEnter(button)
    expect(onPress).toHaveBeenCalledTimes(1)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("quiet and text appearances resolve to different classes", () => {
    renderUi(
      <>
        <Button variant="link">Text</Button>
        <Button variant="link" appearance="quiet">
          Quiet
        </Button>
      </>,
    )
    expect(screen.getByRole("button", { name: "Text" }).className).not.toBe(
      screen.getByRole("button", { name: "Quiet" }).className,
    )
  })
})
