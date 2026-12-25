"use client"

import "@testing-library/jest-dom"
import { fireEvent, render, screen } from "@testing-library/react"

import ToolFrame from "../ToolFrame"

const TOOL = "https://tool.example.com"

const sendFrom = (data: string, origin: string, source: Window | null) =>
  fireEvent(window, new MessageEvent("message", { data, origin, source }))

const sandbox = () => screen.getByTitle("Tool").getAttribute("sandbox")?.split(" ")

const allowed = () => screen.getByTitle("Tool").getAttribute("allow")?.split("; ")

describe("ToolFrame", () => {
  it("answers only its own frame and only from the tool's origins", () => {
    render(
      <ToolFrame url="about:blank" title="Simulation" origins={[TOOL]} allowMediaCapture={false} />,
    )
    const frame = screen.getByTitle<HTMLIFrameElement>("Simulation").contentWindow
    if (!frame) {
      throw new Error("The frame has no window")
    }
    const postMessage = jest.spyOn(frame, "postMessage").mockImplementation(() => undefined)
    const data = { subject: "lti.get_data", message_id: "1", key: "state" }
    const send = (origin: string, source: Window) =>
      fireEvent(window, new MessageEvent("message", { data, origin, source }))

    send("https://evil.example.com", frame)
    send(TOOL, window)
    expect(postMessage).not.toHaveBeenCalled()

    send(TOOL, frame)
    expect(postMessage).toHaveBeenCalledTimes(1)
    expect(postMessage).toHaveBeenCalledWith(
      expect.objectContaining({ subject: "lti.get_data.response", message_id: "1" }),
      TOOL,
    )
  })

  it("lets a tool replace the page, but a content picker not", () => {
    const { rerender } = render(
      <ToolFrame url="about:blank" title="Tool" origins={[TOOL]} allowMediaCapture={false} />,
    )
    expect(sandbox()).toContain("allow-top-navigation-by-user-activation")

    rerender(
      <ToolFrame
        url="about:blank"
        title="Tool"
        origins={[TOOL]}
        allowMediaCapture={false}
        onOwnMessage={jest.fn()}
      />,
    )
    expect(sandbox()).toContain("allow-forms")
    expect(sandbox()?.filter((permission) => permission.includes("navigation"))).toEqual([])
  })

  it("gives permissions to the tool's origins, and media capture only when allowed", () => {
    const login = "https://login.example.com"
    const { rerender } = render(
      <ToolFrame url="/launch" title="Tool" origins={[TOOL, login]} allowMediaCapture={false} />,
    )
    expect(allowed()).toEqual([
      `fullscreen ${TOOL} ${login}`,
      `autoplay ${TOOL} ${login}`,
      `encrypted-media ${TOOL} ${login}`,
      `clipboard-write ${TOOL} ${login}`,
    ])

    rerender(<ToolFrame url="/launch" title="Tool" origins={[TOOL, login]} allowMediaCapture />)
    expect(allowed()).toEqual(
      expect.arrayContaining([
        `microphone ${TOOL} ${login}`,
        `camera ${TOOL} ${login}`,
        `display-capture ${TOOL} ${login}`,
      ]),
    )
  })

  it("passes on messages only from our own pages in its frame", () => {
    const onOwnMessage = jest.fn()
    render(
      <ToolFrame
        url="about:blank"
        title="Picker"
        origins={[TOOL]}
        allowMediaCapture={false}
        onOwnMessage={onOwnMessage}
      />,
    )
    const frame = screen.getByTitle<HTMLIFrameElement>("Picker").contentWindow

    sendFrom("from the tool", TOOL, frame)
    sendFrom("from elsewhere", window.location.origin, window)
    expect(onOwnMessage).not.toHaveBeenCalled()

    sendFrom("from our page", window.location.origin, frame)
    expect(onOwnMessage).toHaveBeenCalledTimes(1)
    expect(onOwnMessage).toHaveBeenCalledWith("from our page")
  })
})
