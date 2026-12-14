"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"
import { useState } from "react"
import { useForm } from "react-hook-form"

import {
  DescriptionList,
  EditableSection,
  TextField,
  ToastRegion,
} from "../../src/shared-module/components"

const SAVE_DELAY_MS = 600

const wrapCss = css`
  max-width: 800px;
  min-height: 420px;
`

const wait = () =>
  new Promise<void>((resolve) => {
    setTimeout(resolve, SAVE_DELAY_MS)
  })

interface NameFields {
  firstName: string
  lastName: string
}

const NameSection: React.FC<{ shouldFail?: boolean }> = ({ shouldFail = false }) => {
  const [saved, setSaved] = useState<NameFields>({ firstName: "Ada", lastName: "Lovelace" })
  const { control, handleSubmit, reset } = useForm<NameFields>({ defaultValues: saved })
  return (
    <div className={wrapCss}>
      <EditableSection
        title="Name and contact"
        onCancel={() => reset(saved)}
        onSave={async () => {
          let isSaved = false
          await handleSubmit(async (values) => {
            await wait()
            if (shouldFail) {
              throw new Error("The server did not answer.")
            }
            setSaved(values)
            isSaved = true
          })()
          return isSaved
        }}
        form={
          <>
            <TextField
              name="firstName"
              control={control}
              label="First name"
              isRequired
              rules={{ required: "Enter your first name" }}
            />
            <TextField name="lastName" control={control} label="Last name" />
          </>
        }
      >
        <DescriptionList
          items={[
            { label: "First name", value: saved.firstName },
            { label: "Last name", value: saved.lastName },
          ]}
        />
      </EditableSection>
      <ToastRegion />
    </div>
  )
}

const meta = {
  title: "Components/EditableSection",
  component: EditableSection,
} satisfies Meta<typeof EditableSection>

export default meta

type Story = StoryObj<typeof NameSection>

export const Playground = {
  render: () => <NameSection />,
} satisfies Story

export const FailedSave = {
  render: () => <NameSection shouldFail />,
} satisfies Story
