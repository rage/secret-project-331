"use client"

import { fireEvent, screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"
import type React from "react"

import { Badge } from "../src/components/Badge"
import { Breadcrumbs } from "../src/components/Breadcrumbs"
import { Button } from "../src/components/Button"
import { DescriptionList } from "../src/components/DescriptionList"
import { Dialog } from "../src/components/Dialog"
import { EmptyState } from "../src/components/EmptyState"
import { ErrorNotice } from "../src/components/ErrorNotice"
import { Infobox } from "../src/components/Infobox"
import { Link } from "../src/components/Link"
import { LoadingRegion } from "../src/components/LoadingRegion"
import { Menu } from "../src/components/Menu"
import { StatTile } from "../src/components/StatTile"
import { StatTileList } from "../src/components/StatTileList"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const CASES: Record<string, React.ReactElement> = {
  Badge: <Badge tone="success">Passed</Badge>,
  Breadcrumbs: (
    <Breadcrumbs items={[{ label: "Courses", href: "/courses" }, { label: "Databases" }]} />
  ),
  Button: <Button variant="primary">Save</Button>,
  DescriptionList: (
    <DescriptionList
      items={[
        { label: "Grade", value: "5" },
        { label: "Completed", value: "20 Nov 2026", secondary: "In English" },
      ]}
    />
  ),
  EmptyState: (
    <EmptyState
      title="No certificates yet"
      hint="A certificate appears here when you complete a course."
      action={<Button variant="secondary">Go to courses</Button>}
    />
  ),
  ErrorNotice: <ErrorNotice error={new Error("Request failed")} retry={() => {}} />,
  Infobox: (
    <Infobox tone="warning" heading="We need your student number">
      Link it in your settings.
    </Infobox>
  ),
  Link: <Link href="/courses">Go to course</Link>,
  StatTileList: (
    <StatTileList ariaLabel="Study overview">
      <StatTile label="Completions" value={11} />
      <StatTile label="Certificates" value={3} href="/certificates" />
    </StatTileList>
  ),
}

describe("axe", () => {
  test.each(Object.entries(CASES))("%s has no violations", async (_name, ui) => {
    const { container } = renderUi(ui)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("a shown LoadingRegion has no violations", async () => {
    const { container } = renderUi(<LoadingRegion delayMs={0} label="Loading courses" />)
    await screen.findByRole("status")
    expect(await axe(container)).toHaveNoViolations()
  })

  // Overlays portal to the body, so axe checks the whole document, which has no landmarks here.
  const OVERLAY_AXE_OPTIONS = { rules: { region: { enabled: false } } }

  test("an open Dialog has no violations", async () => {
    const { baseElement } = renderUi(
      <Dialog open onClose={() => {}} title="Unlink student number">
        <p>Your credits stay registered.</p>
      </Dialog>,
    )
    await screen.findByRole("dialog")
    expect(await axe(baseElement, OVERLAY_AXE_OPTIONS)).toHaveNoViolations()
  })

  test("an open Menu has no violations", async () => {
    const { baseElement } = renderUi(
      <Menu
        aria-label="Account"
        label="Account"
        items={[
          { key: "settings", label: "Settings", href: "/user-settings" },
          { key: "sign-out", label: "Sign out", onAction: () => {} },
        ]}
      />,
    )
    fireEvent.click(screen.getByRole("button", { name: "Account" }))
    await screen.findByRole("menu")
    expect(await axe(baseElement, OVERLAY_AXE_OPTIONS)).toHaveNoViolations()
  })
})
