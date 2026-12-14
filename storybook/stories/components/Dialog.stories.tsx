"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"
import { useState } from "react"

import { Button, ConfirmDialog, Dialog } from "../../src/shared-module/components"
import type { DialogSize } from "../../src/shared-module/components"

const meta = {
  title: "Components/Dialog",
  component: Dialog,
} satisfies Meta<typeof Dialog>

export default meta

type Story = StoryObj<typeof meta>

const DialogExample: React.FC<{ size?: DialogSize }> = ({ size = "normal" }) => {
  const [isOpen, setIsOpen] = useState(false)
  const close = () => setIsOpen(false)
  return (
    <>
      <Button variant="secondary" onPress={() => setIsOpen(true)}>
        Open dialog
      </Button>
      <Dialog
        open={isOpen}
        onClose={close}
        title="Link your student number"
        size={size}
        actions={[
          { label: "Link", variant: "primary", onPress: close },
          { label: "Cancel", variant: "secondary", onPress: close },
        ]}
      >
        <p>We use your student number to register your credits in Sisu.</p>
      </Dialog>
    </>
  )
}

export const WithActions = {
  args: { open: false, onClose: () => {}, title: "", children: null },
  render: () => <DialogExample />,
} satisfies Story

export const Small = {
  ...WithActions,
  render: () => <DialogExample size="small" />,
} satisfies Story

const ConfirmExample: React.FC = () => {
  const [isOpen, setIsOpen] = useState(false)
  return (
    <>
      <Button variant="secondary" onPress={() => setIsOpen(true)}>
        Unlink
      </Button>
      <ConfirmDialog
        open={isOpen}
        onClose={() => setIsOpen(false)}
        title="Unlink your student number?"
        description="Credits that are already registered stay registered."
        confirmLabel="Unlink"
        isDestructive
        onConfirm={() => setIsOpen(false)}
      />
    </>
  )
}

export const Confirm = {
  ...WithActions,
  render: () => <ConfirmExample />,
} satisfies Story
