"use client"

import { css } from "@emotion/css"
import React, { useEffect, useRef } from "react"

import { createPlatformStorage } from "./platformStorage"

// The tool runs under its own origin; it needs its cookies, scripts and forms.
const SANDBOX = [
  "allow-scripts",
  "allow-same-origin",
  "allow-forms",
  "allow-popups",
  "allow-popups-to-escape-sandbox",
  "allow-modals",
  "allow-downloads",
  "allow-storage-access-by-user-activation",
].join(" ")

const FRAME_FEATURES = ["fullscreen", "autoplay", "encrypted-media", "clipboard-write"]
const MEDIA_CAPTURE_FEATURES = ["microphone", "camera", "display-capture"]

/** Names the tool's origins: the frame starts on our own, which a bare feature name would mean. */
function permissionsFor(origins: string[], allowMediaCapture: boolean): string {
  return [...FRAME_FEATURES, ...(allowMediaCapture ? MEDIA_CAPTURE_FEATURES : [])]
    .map((feature) => [feature, ...origins].join(" "))
    .join("; ")
}

interface ToolFrameProps {
  url: string
  title: string
  /** The origins the tool is registered with; others get no permissions, and no answers to messages. */
  origins: string[]
  /** Lets the tool ask for the microphone, the camera and the screen. */
  allowMediaCapture: boolean
  /** Gets the messages of our own pages in the frame, such as the result of a content picker. */
  onOwnMessage?: (message: unknown) => void
}

/** The tool itself, and the storage it reaches with messages to this page. */
const ToolFrame: React.FC<ToolFrameProps> = ({
  url,
  title,
  origins,
  allowMediaCapture,
  onOwnMessage,
}) => {
  const frameRef = useRef<HTMLIFrameElement>(null)
  const originsRef = useRef(origins)
  const onOwnMessageRef = useRef(onOwnMessage)
  useEffect(() => {
    originsRef.current = origins
    onOwnMessageRef.current = onOwnMessage
  }, [origins, onOwnMessage])

  useEffect(() => {
    const answer = createPlatformStorage()
    const onMessage = (event: MessageEvent<unknown>) => {
      const frame = frameRef.current?.contentWindow
      if (!frame || event.source !== frame) {
        return
      }
      if (event.origin === window.location.origin) {
        onOwnMessageRef.current?.(event.data)
        return
      }
      if (!originsRef.current.includes(event.origin)) {
        return
      }
      const reply = answer(event.origin, event.data)
      if (reply) {
        // Only the origin that asked may read the reply, also if the frame has moved on.
        frame.postMessage(reply, event.origin)
      }
    }
    window.addEventListener("message", onMessage)
    return () => window.removeEventListener("message", onMessage)
  }, [])

  return (
    <iframe
      ref={frameRef}
      src={url}
      title={title}
      allow={permissionsFor(origins, allowMediaCapture)}
      // A picker answers inside the frame, and must not replace an editor with unsaved work.
      // oxlint-disable-next-line react/iframe-missing-sandbox
      sandbox={onOwnMessage ? SANDBOX : `${SANDBOX} allow-top-navigation-by-user-activation`}
      className={css`
        display: block;
        width: 100%;
        height: min(800px, 90vh);
        border: none;
      `}
    />
  )
}

export default ToolFrame
