"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import {
  Button,
  dismissAllToasts,
  showToast,
  ToastRegion,
} from "../../src/shared-module/components"

const rowCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  min-height: 320px;
  align-items: flex-start;
`

const meta = {
  title: "Components/Toast",
  component: ToastRegion,
} satisfies Meta<typeof ToastRegion>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {
  render: () => (
    <div className={rowCss}>
      <Button variant="primary" onPress={() => showToast({ tone: "success", title: "Saved" })}>
        Success
      </Button>
      <Button
        variant="secondary"
        onPress={() =>
          showToast({
            tone: "info",
            title: "Link copied",
            description: "Anyone with the link can see your answer.",
          })
        }
      >
        Info with description
      </Button>
      <Button
        variant="danger"
        onPress={() =>
          showToast({
            tone: "error",
            title: "Error",
            description: "The page could not be saved. Check your connection and try again.",
          })
        }
      >
        Error (stays until closed)
      </Button>
      <Button variant="tertiary" onPress={() => showToast({ tone: "loading", title: "Saving" })}>
        Loading
      </Button>
      <Button variant="tertiary" onPress={() => dismissAllToasts()}>
        Dismiss all
      </Button>
      <ToastRegion />
    </div>
  ),
} satisfies Story
