"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"
import type React from "react"

import AsideBlock from "../AsideBlock"

// The real InnerBlocks pulls in the whole ContentRenderer; asides and paragraphs are all these need.
jest.mock("@/components/course-material/ContentRenderer/util/InnerBlocks", () => ({
  __esModule: true,
  default: ({ parentBlockProps }: { parentBlockProps: { data: { innerBlocks: Block[] } } }) => {
    const Aside = jest.requireActual("../AsideBlock").default
    return parentBlockProps.data.innerBlocks.map((block) =>
      block.name === "moocfi/aside" ? (
        <Aside key={block.clientId} id={block.clientId} data={block} />
      ) : (
        <p key={block.clientId}>{block.attributes.content}</p>
      ),
    )
  },
}))

interface Block {
  name: string
  clientId: string
  attributes: Record<string, string>
  innerBlocks: Block[]
}

type AsideProps = React.ComponentProps<typeof AsideBlock>

const paragraph = (clientId: string, content: string): Block => ({
  name: "core/paragraph",
  clientId,
  attributes: { content },
  innerBlocks: [],
})

const aside = (clientId: string, backgroundColor: string, innerBlocks: Block[]): Block => ({
  name: "moocfi/aside",
  clientId,
  attributes: { backgroundColor, separatorColor: "#FFFFFF" },
  innerBlocks,
})

const renderAside = (data: Block) =>
  render(<AsideBlock {...({ id: data.clientId, data } as unknown as AsideProps)} />)

const asideAround = (text: string) => screen.getByText(text).parentElement

describe("AsideBlock", () => {
  it("shows a pale background that differs from the page only by hue", () => {
    renderAside(aside("outer", "#feffca", [paragraph("p", "Yellow box")]))

    const box = asideAround("Yellow box")
    expect(box).toHaveStyle({ background: "#feffca" })
    expect(box).not.toHaveStyle({ borderLeftWidth: "4px" })
  })

  it("shows a white aside inside a colored one as a white box", () => {
    renderAside(
      aside("outer", "#feffca", [aside("inner", "#FFFFFF", [paragraph("p", "White box")])]),
    )

    const inner = asideAround("White box")
    expect(inner).toHaveStyle({ background: "#FFFFFF" })
    expect(inner).not.toHaveStyle({ borderLeftWidth: "4px" })
  })

  it("draws a bar when the aside has no color of its own", () => {
    renderAside(aside("outer", "#FFFFFF", [paragraph("p", "Plain aside")]))

    const box = asideAround("Plain aside")
    expect(box).toHaveStyle({ borderLeftWidth: "4px" })
  })
})
