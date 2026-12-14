"use client"

import React from "react"

import AttentionQueueSection from "@/components/credit-registration/admin/AttentionQueueSection"
import { Stack } from "@/shared-module/components"

/** Everything that needs a person. */
const ErrorsPage: React.FC = () => (
  <Stack gap="2xl">
    <AttentionQueueSection />
  </Stack>
)

export default ErrorsPage
