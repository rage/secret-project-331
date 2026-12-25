"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiRegistrationState } from "@/generated/api/types.generated"
import { Button, useDialog } from "@/shared-module/components"

import { rowCss } from "../styles"
import useRegistrationStateLabel from "./useRegistrationStateLabel"

interface Props {
  name: string
  state: LtiRegistrationState
  /** Replaces the state's own label. */
  stateText?: string
  /** A registration without addresses has nothing to activate. */
  canActivate?: boolean
  isPending: boolean
  /** What deleting breaks. */
  deleteWarning: string
  /** When given, activating asks for confirmation with this as the body. */
  activationDetails?: React.ReactNode
  /** Holds activation back: it would activate what is saved, not what the form shows. */
  hasUnsavedChanges: boolean
  onActivate: () => void
  onDeactivate: () => void
  onDelete: () => void
}

/** The state of a platform or tool registration, and the buttons that change it or delete the registration. */
const RegistrationActions: React.FC<Props> = ({
  name,
  state,
  stateText,
  canActivate = true,
  isPending,
  deleteWarning,
  activationDetails,
  hasUnsavedChanges,
  onActivate,
  onDeactivate,
  onDelete,
}) => {
  const { t } = useTranslation(LTI_NS)
  const stateLabel = useRegistrationStateLabel()
  const { confirm } = useDialog()

  const activate = async () => {
    const confirmed =
      !activationDetails ||
      (await confirm({
        title: t("registration-activate"),
        message: activationDetails,
        confirmLabel: t("registration-activate"),
        emphasizesCancel: true,
      }))
    if (confirmed) {
      onActivate()
    }
  }

  const deactivate = async () => {
    const confirmed = await confirm({
      title: t("registration-deactivate"),
      message: t("registration-deactivate-confirm", { name }),
      confirmLabel: t("registration-deactivate"),
      isDestructive: true,
    })
    if (confirmed) {
      onDeactivate()
    }
  }

  const remove = async () => {
    const confirmed = await confirm({
      title: t("registration-delete"),
      message: `${t("registration-delete-confirm", { name })} ${deleteWarning}`,
      confirmLabel: t("registration-delete"),
      isDestructive: true,
    })
    if (confirmed) {
      onDelete()
    }
  }

  return (
    <div className={rowCss}>
      <span>{t("registration-state", { state: stateText ?? stateLabel(state) })}</span>
      {state === "active" && (
        <Button variant="secondary" size="medium" disabled={isPending} onClick={deactivate}>
          {t("registration-deactivate")}
        </Button>
      )}
      {state !== "active" && canActivate && (
        <Button
          variant="secondary"
          size="medium"
          disabled={isPending || hasUnsavedChanges}
          onClick={activate}
        >
          {t("registration-activate")}
        </Button>
      )}
      <Button variant="danger" size="medium" disabled={isPending} onClick={remove}>
        {t("registration-delete")}
      </Button>
      {state !== "active" && hasUnsavedChanges && <span>{t("registration-activate-unsaved")}</span>}
    </div>
  )
}

export default RegistrationActions
