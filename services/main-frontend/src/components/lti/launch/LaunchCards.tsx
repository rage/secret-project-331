"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { AuthCard } from "@/components/auth/AuthCard"
import { LTI_NS } from "@/components/lti/constants"
import ErrorReference from "@/components/lti/ErrorReference"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { Link } from "@/shared-module/components"

import { explanationKey, type LaunchRefusal } from "./launchErrors"

const WARNING = "warning"

interface TitledCardProps {
  title: string
  lede: string
  isWarning?: boolean
  headingRef?: React.Ref<HTMLHeadingElement> | undefined
  children?: React.ReactNode
}

/** A whole page of a launch: its title is also the tab's. */
export const TitledCard: React.FC<TitledCardProps> = ({
  title,
  lede,
  isWarning = false,
  headingRef,
  children,
}) => {
  usePageTitle(title)
  return (
    <AuthCard
      title={title}
      lede={lede}
      statusIcon={isWarning ? WARNING : undefined}
      headingRef={headingRef}
    >
      {children}
    </AuthCard>
  )
}

export const LaunchError: React.FC<{
  refusal: LaunchRefusal
  headingRef?: React.Ref<HTMLHeadingElement>
  backUrl?: string | null
}> = ({ refusal, headingRef, backUrl }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <TitledCard
      headingRef={headingRef}
      title={t("link-error-title")}
      lede={t(explanationKey(refusal.problem))}
      isWarning
    >
      <ErrorReference errorCode={refusal.error_code} referenceId={refusal.reference_id} />
      {backUrl && (
        <p>
          <Link href={backUrl}>{t("link-error-back")}</Link>
        </p>
      )}
    </TitledCard>
  )
}
