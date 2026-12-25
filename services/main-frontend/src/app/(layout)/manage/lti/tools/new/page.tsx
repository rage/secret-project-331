"use client"

import { useQuery } from "@tanstack/react-query"
import { useRouter } from "next/navigation"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import {
  type ToolFormValues,
  toolToForm,
  toolToPayload,
} from "@/components/lti/registrations/formValues"
import ToolForm from "@/components/lti/registrations/ToolForm"
import { stackCss } from "@/components/lti/styles"
import {
  createLtiToolRegistrationMutation,
  listLtiToolGrantableScopesOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageLtiToolRoute } from "@/shared-module/common/utils/ltiRoutes"
import { QueryResult } from "@/shared-module/components"

export default function NewLtiToolPage() {
  const { t } = useTranslation(LTI_NS)
  const router = useRouter()
  const grantableScopes = useQuery(listLtiToolGrantableScopesOptions())
  const form = useForm<ToolFormValues>({ values: toolToForm(grantableScopes.data ?? []) })
  const create = useToastMutationOptions(
    createLtiToolRegistrationMutation(),
    { notify: true, method: "POST" },
    { onSuccess: (tool) => router.push(manageLtiToolRoute(tool.id)) },
  )

  return (
    <div className={stackCss}>
      <h1 className={pageTitleCss}>{t("registration-add-tool")}</h1>
      <QueryResult query={grantableScopes} treatEmptyAsData>
        {(scopes) => (
          <ToolForm
            form={form}
            scopes={scopes}
            isSaving={create.isPending}
            onSubmit={(values) => create.mutate({ body: toolToPayload(values, scopes) })}
          />
        )}
      </QueryResult>
    </div>
  )
}
