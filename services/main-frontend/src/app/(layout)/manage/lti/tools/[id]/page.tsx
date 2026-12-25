"use client"

import { useQuery } from "@tanstack/react-query"
import { useParams, useRouter } from "next/navigation"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import {
  type ToolFormValues,
  toolToForm,
  toolToPayload,
} from "@/components/lti/registrations/formValues"
import RegistrationActions from "@/components/lti/registrations/RegistrationActions"
import SetupValuesPanel from "@/components/lti/registrations/SetupValuesPanel"
import StaleNotice from "@/components/lti/registrations/StaleNotice"
import TestLaunch from "@/components/lti/registrations/TestLaunch"
import ToolCheck from "@/components/lti/registrations/ToolCheck"
import ToolDeployments from "@/components/lti/registrations/ToolDeployments"
import ToolForm from "@/components/lti/registrations/ToolForm"
import useStaleRegistration from "@/components/lti/registrations/useStaleRegistration"
import { stackCss } from "@/components/lti/styles"
import {
  deleteLtiToolRegistrationMutation,
  getLtiToolRegistrationOptions,
  getLtiToolSetupValuesOptions,
  listLtiToolGrantableScopesOptions,
  setLtiToolRegistrationStateMutation,
  updateLtiToolRegistrationMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiToolRegistration } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageLtiToolsRoute } from "@/shared-module/common/utils/ltiRoutes"
import { Infobox, QueryResult, SectionCard } from "@/shared-module/components"

const ACTIVE = "active"
const INACTIVE = "inactive"

export default function LtiToolPage() {
  const { t, i18n } = useTranslation(LTI_NS)
  const router = useRouter()
  const { id } = useParams<{ id: string }>()
  const path = { id }
  const tool = useQuery(getLtiToolRegistrationOptions({ path }))
  const setup = useQuery(getLtiToolSetupValuesOptions({ path }))
  const grantableScopes = useQuery(listLtiToolGrantableScopesOptions())
  const refetch = () => tool.refetch()
  const stale = useStaleRegistration(refetch)
  const savedForm = (saved?: LtiToolRegistration) => toolToForm(grantableScopes.data ?? [], saved)
  // Starts over only when a saved value changes, so a new state keeps the unsaved edits.
  const form = useForm<ToolFormValues>({ values: savedForm(tool.data?.registration) })
  const { isDirty } = form.formState

  const update = useToastMutationOptions(
    updateLtiToolRegistrationMutation(),
    { notify: true, method: "PUT" },
    {
      ...stale.options,
      onSuccess: async (saved) => {
        form.reset(savedForm(saved))
        await refetch()
      },
    },
  )
  const setState = useToastMutationOptions(
    setLtiToolRegistrationStateMutation(),
    { notify: true, method: "PUT" },
    { ...stale.options, onSuccess: refetch },
  )
  const remove = useToastMutationOptions(
    deleteLtiToolRegistrationMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: () => router.push(manageLtiToolsRoute()) },
  )

  return (
    <QueryResult query={tool}>
      {({ registration: shown, deployments }) => (
        <div className={stackCss}>
          <h1 className={pageTitleCss}>{shown.name}</h1>
          {stale.isStale && <StaleNotice />}
          {shown.state !== ACTIVE && (
            <Infobox tone="warning">{t("registration-activate-tool-effect")}</Infobox>
          )}
          <RegistrationActions
            name={shown.name}
            state={shown.state}
            isPending={setState.isPending || remove.isPending}
            hasUnsavedChanges={isDirty}
            onActivate={() =>
              setState.mutate({ path, body: { state: ACTIVE, updated_at: shown.updated_at } })
            }
            onDeactivate={() => setState.mutate({ path, body: { state: INACTIVE } })}
            deleteWarning={t("registration-delete-tool-warning")}
            onDelete={() => remove.mutate({ path })}
          />
          <QueryResult query={setup} contentClassName={stackCss}>
            {(values) => (
              <>
                <TestLaunch url={values.test_launch_url} state={shown.state} />
                {values.last_token_refusal && (
                  <Infobox tone="warning">
                    {t("registration-last-token-refusal", {
                      time: new Date(values.last_token_refusal.refused_at).toLocaleString(
                        i18n.language,
                      ),
                      reason: values.last_token_refusal.code,
                    })}
                  </Infobox>
                )}
                <SetupValuesPanel
                  title={t("registration-setup-values-tool")}
                  items={[
                    { label: t("registration-issuer"), value: values.issuer },
                    { label: t("registration-client-id"), value: values.client_id },
                    {
                      label: t("registration-deployment-id"),
                      hint: t("registration-deployment-id-help"),
                      value: values.deployment_id,
                    },
                    { label: t("registration-auth-url"), value: values.auth_url },
                    { label: t("registration-token-url"), value: values.token_url },
                    {
                      label: t("registration-assertion-audience"),
                      hint: t("registration-assertion-audience-help"),
                      value: values.token_audience,
                    },
                    { label: t("registration-jwks-url"), value: values.jwks_url },
                  ]}
                />
              </>
            )}
          </QueryResult>
          <ToolCheck key={`check-${shown.updated_at}`} toolId={id} />
          <ToolDeployments toolId={id} deployments={deployments} onChange={refetch} />
          <SectionCard title={t("registration-edit")}>
            <QueryResult query={grantableScopes} treatEmptyAsData>
              {(scopes) => (
                <ToolForm
                  form={form}
                  scopes={scopes}
                  isSaving={update.isPending}
                  onSubmit={(values) => {
                    const registration = toolToPayload(values, scopes)
                    update.mutate({ path, body: { updated_at: shown.updated_at, registration } })
                  }}
                />
              )}
            </QueryResult>
          </SectionCard>
        </div>
      )}
    </QueryResult>
  )
}
