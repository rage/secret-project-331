"use client"

import React from "react"
import type { Control } from "react-hook-form"

import type { LtiToolLinkSettings } from "@/generated/api/types.generated"
import {
  formatCustomParameters,
  parseCustomParameters,
} from "@/shared-module/common/utils/ltiCustomParameters"
import { isWebUrl } from "@/shared-module/common/utils/validation"
import { Checkbox, TextArea, TextField } from "@/shared-module/components"

import { useLtiTranslation } from "./useLtiTranslation"

export interface LinkSettingsValues {
  title: string
  description: string
  target_link_uri: string
  custom_parameters: string
  opens_in_new_window: boolean
}

export const settingsToForm = (settings?: LtiToolLinkSettings): LinkSettingsValues => ({
  title: settings?.title ?? "",
  description: settings?.description ?? "",
  target_link_uri: settings?.target_link_uri ?? "",
  custom_parameters: formatCustomParameters(settings?.custom_parameters ?? {}),
  opens_in_new_window: settings?.opens_in_new_window ?? false,
})

export const formToSettings = (values: LinkSettingsValues): LtiToolLinkSettings => ({
  title: values.title.trim(),
  description: values.description.trim() || null,
  target_link_uri: values.target_link_uri.trim() || null,
  custom_parameters: parseCustomParameters(values.custom_parameters) ?? {},
  opens_in_new_window: values.opens_in_new_window,
})

const LinkSettingsFields: React.FC<{ control: Control<LinkSettingsValues> }> = ({ control }) => {
  const { t } = useLtiTranslation()
  return (
    <>
      <TextField
        name="title"
        control={control}
        label={t("tool-block-field-title")}
        isRequired
        rules={{ validate: (value) => value.trim() !== "" || t("registration-required") }}
      />
      <TextArea name="description" control={control} label={t("registration-description")} />
      <TextField
        name="target_link_uri"
        control={control}
        label={t("tool-block-field-target")}
        description={t("tool-block-field-target-help")}
        rules={{
          validate: (value) =>
            value.trim() === "" || isWebUrl(value) || t("registration-invalid-url"),
        }}
      />
      <TextArea
        name="custom_parameters"
        control={control}
        label={t("tool-block-field-parameters")}
        description={t("tool-block-field-parameters-help")}
        rules={{
          validate: (value) =>
            parseCustomParameters(value) !== null || t("registration-custom-parameters-invalid"),
        }}
      />
      <Checkbox
        name="opens_in_new_window"
        control={control}
        label={t("tool-block-field-new-window")}
      />
    </>
  )
}

export default LinkSettingsFields
