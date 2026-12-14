"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import StudentNumberCard from "@/components/credit-registration/StudentNumberCard"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { Stack } from "@/shared-module/components"

const StudentNumberSettingsPage: React.FC = () => {
  const { t } = useTranslation()
  usePageTitle(t("heading-student-number"), { order: 10 })

  return (
    <Stack gap="xl">
      <StudentNumberCard />
    </Stack>
  )
}

export default StudentNumberSettingsPage
