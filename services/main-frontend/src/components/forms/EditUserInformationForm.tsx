"use client"

import { css } from "@emotion/css"
import { useQueryClient } from "@tanstack/react-query"
import { Pencil } from "@vectopus/atlas-icons-react"
import React, { useMemo } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { refetchEmailVerificationStatusForUser } from "@/components/EmailVerificationSection"
import { updateUserInfo } from "@/generated/api/sdk.generated"
import type { UserDetail } from "@/generated/api/types.generated"
import { refetchUserDetailsForUser } from "@/hooks/useUserDetailsForUserQuery"
import { isAppApiError } from "@/shared-module/common/errors/AppApiError"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import countries from "@/shared-module/common/locales/en/countries.json"
import { atLeast, Checkbox, ComboBox, EditableSection, TextField } from "@/shared-module/components"

const dtCss = css`
  font-size: var(--font-size-0);
  font-weight: 500;
  text-transform: uppercase;
  letter-spacing: 0.03em;
  color: var(--text-muted);
  margin-bottom: var(--space-2);
`

const ddCss = css`
  font-size: var(--font-size-2);
  color: var(--text-default);
  font-weight: 500;
  margin: 0;
`

const valueGridCss = css`
  display: grid;
  gap: var(--space-4);
  margin: 0;

  ${atLeast("md")} {
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-4) var(--space-5);
  }
`

const fullRowCss = css`
  ${atLeast("md")} {
    grid-column: span 2;
  }
`

const consentCss = css`
  padding-top: var(--space-4);
  border-top: 1px solid var(--border-divider);
`

const consentTextCss = css`
  margin: 0 0 var(--space-3-5);
  color: var(--color-gray-600);
  font-size: var(--font-size-1);
  line-height: 1.5;
`

const plainListCss = css`
  margin: 0;
`

const fieldGridCss = css`
  display: grid;
  gap: var(--space-4);

  ${atLeast("md")} {
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-4-5);
  }
`

const isEmailTakenError = (error: unknown) =>
  isAppApiError(error) && error.messageKey === "email_already_used_by_another_account"

interface SelectUserInfoFormFields {
  email: string
  first_name: string
  last_name: string
  country: string
  emailCommunicationConsent: boolean
}

interface SelectUserInfoFormProps {
  email: string
  firstName: string
  lastName: string
  country: string
  emailCommunicationConsent: boolean
}

export const EditUserInformationForm: React.FC<SelectUserInfoFormProps> = ({
  firstName,
  lastName,
  country,
  emailCommunicationConsent,
  email,
}) => {
  const { t } = useTranslation()
  const { t: tCountries } = useTranslation("countries")
  const queryClient = useQueryClient()
  const { handleSubmit, control, reset, setFocus, setError } = useForm<SelectUserInfoFormFields>({
    // oxlint-disable-next-line i18next/no-literal-string
    mode: "onChange",
    defaultValues: {
      email,
      first_name: firstName,
      last_name: lastName,
      country: country,
      emailCommunicationConsent: emailCommunicationConsent,
    },
  })

  const countriesOptions = useMemo(
    () =>
      Object.entries(countries).map(([code]) => ({
        value: code,
        label: tCountries(code as keyof typeof countries),
      })),
    [tCountries],
  )

  const postUserCountryMutation = useToastMutation<UserDetail, unknown, SelectUserInfoFormFields>(
    // oxlint-disable-next-line require-await -- async for the mutation Promise contract
    async (data) => {
      const {
        email: submittedEmail,
        first_name,
        last_name,
        country: submittedCountry,
        emailCommunicationConsent: submittedEmailConsent,
      } = data
      return updateUserInfo({
        body: {
          email: submittedEmail,
          first_name,
          last_name,
          country: submittedCountry,
          email_communication_consent: submittedEmailConsent,
        },
      })
    },
    // The section shows the "Saved" toast and a failed save inline.
    { notify: false },
    {
      onSuccess: async () => {
        await refetchUserDetailsForUser(queryClient)
        // Backend clears email_verified_at on an address change, so the card needs a refetch.
        await refetchEmailVerificationStatusForUser(queryClient)
      },
    },
  )

  const handleCancel = () => {
    reset({
      email,
      first_name: firstName,
      last_name: lastName,
      country: country,
      emailCommunicationConsent: emailCommunicationConsent,
    })
  }

  const save = async (): Promise<boolean> => {
    let isSaved = false
    await handleSubmit(async (values) => {
      try {
        await postUserCountryMutation.mutateAsync(values)
        isSaved = true
      } catch (error) {
        if (!isEmailTakenError(error)) {
          throw error
        }
        // oxlint-disable-next-line i18next/no-literal-string
        setError("email", { type: "server", message: t("email-already-used-by-another-account") })
      }
    })()
    return isSaved
  }

  const selectedCountryLabel = useMemo(() => {
    if (!country) {
      return ""
    }
    return tCountries(country as keyof typeof countries)
  }, [country, tCountries])

  const fields = (
    <>
      <div className={fieldGridCss}>
        <div className={fullRowCss}>
          <TextField
            name="email"
            control={control}
            label={t("email")}
            type="email"
            autoComplete="email"
            placeholder={t("email")}
            isRequired
            rules={{
              required: t("required-field"),
              validate: {
                isValidEmail: (value) =>
                  value.split("").indexOf("@") !== -1 || t("enter-a-valid-email"),
              },
            }}
          />
        </div>

        <TextField
          name="first_name"
          control={control}
          label={t("first-name")}
          autoComplete="given-name"
          placeholder={t("enter-first-name")}
          isRequired
          rules={{ required: t("required-field") }}
        />

        <TextField
          name="last_name"
          control={control}
          label={t("last-name")}
          autoComplete="family-name"
          placeholder={t("enter-last-name")}
          isRequired
          rules={{ required: t("required-field") }}
        />

        <ComboBox
          name="country"
          autoComplete="country-name"
          control={control}
          label={t("enter-country-question")}
          items={countriesOptions}
          getItemKey={(item) => item.value}
          getItemTextValue={(item) => item.label}
          isRequired
          rules={{ required: t("required-field") }}
          placeholder={t("label-select-country")}
        >
          {(item) => item.label}
        </ComboBox>
      </div>

      <Checkbox
        name="emailCommunicationConsent"
        control={control}
        label={t("email-communication-consent-checkbox-text")}
      />
    </>
  )

  return (
    <EditableSection
      title={t("user-settings-personal-info")}
      editLabel={t("user-settings-edit-profile")}
      editIcon={<Pencil size={14} />}
      form={fields}
      onSave={save}
      onCancel={handleCancel}
      // oxlint-disable-next-line i18next/no-literal-string
      focusFirstField={() => setFocus("email")}
      data-testid="personal-information-section"
      data-testid-edit="edit-profile-button"
    >
      <dl className={valueGridCss}>
        <div className={fullRowCss}>
          <dt className={dtCss}>{t("email")}</dt>
          <dd data-testid="personal-info-email-value" className={ddCss}>
            {email || "-"}
          </dd>
        </div>

        <div>
          <dt className={dtCss}>{t("first-name")}</dt>
          <dd data-testid="personal-info-first-name-value" className={ddCss}>
            {firstName || "-"}
          </dd>
        </div>

        <div>
          <dt className={dtCss}>{t("last-name")}</dt>
          <dd data-testid="personal-info-last-name-value" className={ddCss}>
            {lastName || "-"}
          </dd>
        </div>

        <div>
          <dt className={dtCss}>{t("enter-country-question")}</dt>
          <dd data-testid="personal-info-country-value" className={ddCss}>
            {selectedCountryLabel || "-"}
          </dd>
        </div>
      </dl>

      <div className={consentCss}>
        <p className={consentTextCss}>{t("email-communication-consent-checkbox-text")}</p>
        <dl className={plainListCss}>
          <dt className={dtCss}>{t("status")}</dt>
          <dd data-testid="personal-info-email-consent-value" className={ddCss}>
            {emailCommunicationConsent ? t("yes") : t("no")}
          </dd>
        </dl>
      </div>
    </EditableSection>
  )
}

export default EditUserInformationForm
