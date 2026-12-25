"use client"

import React from "react"
import type { Control, UseFormReturn } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { parseCustomParameters } from "@/shared-module/common/utils/ltiCustomParameters"
import { isWebUrl } from "@/shared-module/common/utils/validation"
import { Button, Checkbox, FormSection, TextArea, TextField } from "@/shared-module/components"

import { stackCss, startCss } from "../styles"
import { type KeyFormValues, scopeKey, splitLines, type ToolFormValues } from "./formValues"
import KeyFields from "./KeyFields"
import useUrlRules from "./useUrlRules"

interface Props {
  form: UseFormReturn<ToolFormValues>
  /** Those that a tool can be given. */
  scopes: string[]
  isSaving: boolean
  onSubmit: (values: ToolFormValues) => unknown
}

const ToolForm: React.FC<Props> = ({ form, scopes, isSaving, onSubmit }) => {
  const { t } = useTranslation(LTI_NS)
  const rules = useUrlRules()
  const { control, handleSubmit } = form

  const scopeLabels: Record<string, string> = {
    "https://purl.imsglobal.org/spec/lti-ags/scope/lineitem.readonly": t(
      "registration-scope-line-item-readonly",
    ),
    "https://purl.imsglobal.org/spec/lti-ags/scope/score": t("registration-scope-score"),
  }

  return (
    <form className={stackCss} noValidate onSubmit={handleSubmit((values) => onSubmit(values))}>
      <TextField
        name="name"
        control={control}
        label={t("registration-name")}
        isRequired
        rules={rules.text}
      />
      <TextField
        name="login_url"
        control={control}
        label={t("registration-login-url")}
        isRequired
        rules={rules.url}
      />
      <TextField
        name="target_link_uri"
        control={control}
        label={t("registration-target-link-uri")}
        isRequired
        rules={rules.url}
      />
      <TextArea
        name="redirect_uris"
        control={control}
        label={t("registration-redirect-uris")}
        description={t("registration-redirect-uris-help")}
        autoResize
        isRequired
        rules={{
          validate: (value) => {
            const uris = splitLines(value)
            if (uris.length === 0) {
              return t("registration-required")
            }
            return uris.every((uri) => isWebUrl(uri)) || t("registration-invalid-url")
          },
        }}
      />
      <TextField
        name="deep_linking_url"
        control={control}
        label={t("registration-deep-linking-url")}
        rules={rules.optionalUrl}
      />
      <TextArea
        name="custom_parameters"
        control={control}
        label={t("registration-custom-parameters")}
        description={t("registration-custom-parameters-help")}
        autoResize
        rules={{
          validate: (value) =>
            parseCustomParameters(value) !== null || t("registration-custom-parameters-invalid"),
        }}
      />
      <KeyFields control={control as unknown as Control<KeyFormValues>} />
      <FormSection title={t("registration-privacy")} headingLevel={3}>
        <div className={stackCss}>
          <p>{t("registration-privacy-launch")}</p>
          <p>{t("registration-privacy-names")}</p>
          <Checkbox name="share_name" control={control} label={t("registration-share-name")} />
          <Checkbox name="share_email" control={control} label={t("registration-share-email")} />
          <TextField
            name="operator_name"
            control={control}
            label={t("registration-operator")}
            description={t("registration-operator-help")}
            rules={{ maxLength: { value: 200, message: t("registration-operator-too-long") } }}
          />
          <TextField
            name="privacy_policy_url"
            control={control}
            label={t("registration-privacy-policy-url")}
            description={t("registration-privacy-policy-url-help")}
            rules={rules.optionalUrl}
          />
        </div>
      </FormSection>
      <FormSection title={t("registration-frame")} headingLevel={3}>
        <div className={stackCss}>
          <p>{t("registration-frame-help")}</p>
          <Checkbox
            name="allow_media_capture"
            control={control}
            label={t("registration-allow-media-capture")}
          />
        </div>
      </FormSection>
      {scopes.length > 0 && (
        <FormSection title={t("registration-scopes")} headingLevel={3}>
          <div className={stackCss}>
            {scopes.map((scope) => (
              <Checkbox
                key={scope}
                name={`scopes.${scopeKey(scope)}`}
                control={control}
                label={scopeLabels[scope] ?? scope}
              />
            ))}
          </div>
        </FormSection>
      )}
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

export default ToolForm
