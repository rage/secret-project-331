"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { Button, useDialog } from "@/shared-module/components"

import { rowCss } from "../styles"

interface Props {
  /** Names the deployment in the button and the confirmation. */
  name: string
  onRemove: () => void
  children: React.ReactNode
}

const DeploymentRow: React.FC<Props> = ({ name, onRemove, children }) => {
  const { t } = useTranslation(LTI_NS)
  const { confirm } = useDialog()

  const remove = async () => {
    const confirmed = await confirm({
      message: t("registration-remove-deployment-confirm", { name }),
      confirmLabel: t("registration-remove"),
      isDestructive: true,
    })
    if (confirmed) {
      onRemove()
    }
  }

  return (
    <li className={rowCss}>
      {children}
      <Button
        variant="tertiary"
        size="small"
        aria-label={t("registration-remove-deployment", { name })}
        onClick={remove}
      >
        {t("registration-remove")}
      </Button>
    </li>
  )
}

export default DeploymentRow
