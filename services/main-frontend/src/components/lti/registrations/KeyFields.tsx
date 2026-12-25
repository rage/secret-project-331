"use client"

import React from "react"
import type { Control } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { TextArea, TextField } from "@/shared-module/components"

import { hasExactlyOneKey, type KeyFormValues } from "./formValues"
import useUrlRules from "./useUrlRules"

/** The other system's public key: a key set URL or a pasted PEM. */
const KeyFields: React.FC<{ control: Control<KeyFormValues> }> = ({ control }) => {
  const { t } = useTranslation(LTI_NS)
  const { optionalUrl } = useUrlRules()

  return (
    <>
      <TextField
        name="jwks_url"
        control={control}
        label={t("registration-jwks-url")}
        description={t("registration-key-help")}
        rules={{
          validate: {
            oneKey: (_value, values) => hasExactlyOneKey(values) || t("registration-one-key"),
            url: optionalUrl.validate,
          },
        }}
      />
      <TextArea
        name="public_key_pem"
        control={control}
        label={t("registration-public-key-pem")}
        autoResize
        rules={{
          validate: (_value, values) => hasExactlyOneKey(values) || t("registration-one-key"),
        }}
      />
    </>
  )
}

export default KeyFields
