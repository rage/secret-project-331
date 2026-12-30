"use client"

import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/shared-module/components"

import { BUTTON_SECONDARY, CREDIT_REGISTRATION_NS } from "../constants"
import { fieldActionCss } from "../styles"
import CourseEnroleesDialog from "./CourseEnroleesDialog"

/**
 * Beside a student number field: opens the course's enrollment lists to pick someone from, so the
 * admin doesn't have to open Sisu just to copy a number.
 */
const PickFromEnrollmentsButton: React.FC<{
  courseOrTargetId: string
  courseName: string
  onPick: (studentNumber: string) => void
}> = ({ courseOrTargetId, courseName, onPick }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isOpen, setIsOpen] = useState(false)
  return (
    <>
      <Button
        variant={BUTTON_SECONDARY}
        size="medium"
        className={fieldActionCss}
        onPress={() => setIsOpen(true)}
      >
        {t("credit-registration-look-into-pick-from-enrollments")}
      </Button>
      {isOpen && (
        <CourseEnroleesDialog
          isOpen
          onClose={() => setIsOpen(false)}
          courseOrTargetId={courseOrTargetId}
          courseName={courseName}
          onPick={onPick}
        />
      )}
    </>
  )
}

export default PickFromEnrollmentsButton
