"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import EmailVerificationSection from "@/components/EmailVerificationSection"
import ChangeUserPasswordForm from "@/components/forms/ChangeUserPasswordForm"
import { EditUserInformationForm } from "@/components/forms/EditUserInformationForm"
import { useUserDetailsForUserQuery } from "@/hooks/useUserDetailsForUserQuery"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { Card, QueryResult } from "@/shared-module/components"

const AccountSettingsPage: React.FC = () => {
  const { t } = useTranslation()
  // Higher order than the parent user-settings layout so this specific page title wins deterministically.
  usePageTitle(t("title-account-settings"), { order: 10 })

  const getUserDetails = useUserDetailsForUserQuery()

  return (
    <QueryResult
      query={getUserDetails}
      contentClassName={css`
        display: flex;
        flex-direction: column;
        gap: 1.25rem;
        ${respondToOrLarger.md} {
          gap: 1.5rem;
        }
      `}
    >
      {(data) => (
        <>
          <EditUserInformationForm
            firstName={data.first_name ?? ""}
            lastName={data.last_name ?? ""}
            country={data.country ?? ""}
            emailCommunicationConsent={data.email_communication_consent ?? false}
            email={data.email}
          />

          <EmailVerificationSection />

          <Card title={t("user-settings-password-security")}>
            <ChangeUserPasswordForm />
          </Card>
        </>
      )}
    </QueryResult>
  )
}

export default AccountSettingsPage
