"use client"

import { useRouter } from "next/navigation"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import {
  platformToDraft,
  platformToForm,
  platformToPayload,
} from "@/components/lti/registrations/formValues"
import PlatformForm from "@/components/lti/registrations/PlatformForm"
import PlatformSetupValues from "@/components/lti/registrations/PlatformSetupValues"
import { stackCss } from "@/components/lti/styles"
import {
  createLtiPlatformDraftMutation,
  createLtiPlatformRegistrationMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageLtiPlatformRoute } from "@/shared-module/common/utils/ltiRoutes"
import { SectionCard } from "@/shared-module/components"

export default function NewLtiPlatformPage() {
  const { t } = useTranslation(LTI_NS)
  const router = useRouter()
  const draftForm = useForm({ defaultValues: platformToForm() })
  const form = useForm({ defaultValues: platformToForm() })
  const openPlatform = ({ id }: { id: string }) => router.push(manageLtiPlatformRoute(id))
  const create = useToastMutationOptions(
    createLtiPlatformRegistrationMutation(),
    { notify: true, method: "POST" },
    { onSuccess: openPlatform },
  )

  const createDraft = useToastMutationOptions(
    createLtiPlatformDraftMutation(),
    { notify: true, method: "POST" },
    { onSuccess: openPlatform },
  )

  return (
    <div className={stackCss}>
      <h1 className={pageTitleCss}>{t("registration-add-platform")}</h1>
      <SectionCard title={t("registration-link-title")}>
        <p>{t("registration-draft-intro")}</p>
        <PlatformForm
          form={draftForm}
          isDraft
          isSaving={createDraft.isPending}
          onSubmit={(values) => createDraft.mutate({ body: platformToDraft(values) })}
        />
      </SectionCard>
      <SectionCard title={t("registration-manual-title")}>
        <PlatformSetupValues />
        <PlatformForm
          form={form}
          isSaving={create.isPending}
          onSubmit={(values) => create.mutate({ body: platformToPayload(values) })}
        />
      </SectionCard>
    </div>
  )
}
