"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"
import { useForm } from "react-hook-form"

import { Checkbox, CheckboxGroup } from "../../src/shared-module/components"

function GroupStory(props: { description?: string; errorMessage?: string }) {
  const { control } = useForm<{ email: boolean; sms: boolean }>({
    defaultValues: { email: true, sms: false },
  })

  return (
    <CheckboxGroup label="Notifications" {...props}>
      <Checkbox name="email" control={control} label="Email" />
      <Checkbox name="sms" control={control} label="Text message" />
    </CheckboxGroup>
  )
}

const meta = {
  title: "Components/CheckboxGroup",
  component: GroupStory,
} satisfies Meta<typeof GroupStory>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const WithDescription = {
  args: { description: "You can choose both." },
} satisfies Story

export const WithError = {
  args: { errorMessage: "Choose at least one." },
} satisfies Story
