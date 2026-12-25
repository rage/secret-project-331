"use client"

import React from "react"
import type { Control, UseFormReturn } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { Button, TextArea, TextField } from "@/shared-module/components"

import { stackCss, startCss } from "../styles"
import type { KeyFormValues, PlatformFormValues } from "./formValues"
import KeyFields from "./KeyFields"
import useUrlRules from "./useUrlRules"

interface Props {
  form: UseFormReturn<PlatformFormValues>
  isSaving: boolean
  /** Only the fields an admin fills before the platform registers. */
  isDraft?: boolean
  onSubmit: (values: PlatformFormValues) => unknown
}

const PlatformForm: React.FC<Props> = ({ form, isSaving, isDraft, onSubmit }) => {
  const { t } = useTranslation(LTI_NS)
  const rules = useUrlRules()
  const { control, handleSubmit } = form

  return (
    <form className={stackCss} noValidate onSubmit={handleSubmit((values) => onSubmit(values))}>
      <TextField
        name="name"
        control={control}
        label={t("registration-name")}
        isRequired
        rules={rules.text}
      />
      {!isDraft && (
        <>
          <TextField
            name="issuer"
            control={control}
            label={t("registration-issuer")}
            isRequired
            rules={rules.url}
          />
          <TextField
            name="client_id"
            control={control}
            label={t("registration-client-id")}
            isRequired
            rules={rules.text}
          />
          <TextField
            name="auth_login_url"
            control={control}
            label={t("registration-auth-url")}
            isRequired
            rules={rules.url}
          />
          <TextField
            name="auth_token_url"
            control={control}
            label={t("registration-token-url")}
            description={t("registration-token-url-help")}
            isRequired
            rules={rules.url}
          />
          <TextField
            name="token_audience"
            control={control}
            label={t("registration-token-audience")}
            description={t("registration-token-audience-help")}
          />
          <KeyFields control={control as unknown as Control<KeyFormValues>} />
        </>
      )}
      <TextArea
        name="extra_origins"
        control={control}
        label={t("registration-extra-origins")}
        description={t("registration-extra-origins-help")}
      />
      <Button
        type="submit"
        variant="primary"
        size="medium"
        className={startCss}
        disabled={isSaving}
      >
        {t("registration-save")}
      </Button>
    </form>
  )
}

export default PlatformForm
