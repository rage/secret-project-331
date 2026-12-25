"use client"

import { useQuery } from "@tanstack/react-query"
import { useParams, useRouter } from "next/navigation"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { pageTitleCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import PlatformConnectionCheck from "@/components/lti/health/PlatformConnectionCheck"
import {
  addedOrigins,
  type PlatformFormValues,
  platformStatus,
  platformToDraft,
  platformToForm,
  platformToPayload,
} from "@/components/lti/registrations/formValues"
import PlatformActivationDetails from "@/components/lti/registrations/PlatformActivationDetails"
import PlatformDeployments from "@/components/lti/registrations/PlatformDeployments"
import PlatformForm from "@/components/lti/registrations/PlatformForm"
import PlatformSetupValues from "@/components/lti/registrations/PlatformSetupValues"
import RegistrationActions from "@/components/lti/registrations/RegistrationActions"
import RegistrationLinkPanel from "@/components/lti/registrations/RegistrationLinkPanel"
import StaleNotice from "@/components/lti/registrations/StaleNotice"
import usePlatformStatusLabel from "@/components/lti/registrations/usePlatformStatusLabel"
import useStaleRegistration from "@/components/lti/registrations/useStaleRegistration"
import { stackCss } from "@/components/lti/styles"
import {
  createLtiPlatformRegistrationLinkMutation,
  deleteLtiPlatformRegistrationMutation,
  getLtiPlatformRegistrationOptions,
  setLtiPlatformRegistrationStateMutation,
  updateLtiPlatformDraftMutation,
  updateLtiPlatformRegistrationMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiPlatformRegistration } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { manageLtiPlatformsRoute } from "@/shared-module/common/utils/ltiRoutes"
import { QueryResult, SectionCard, useDialog } from "@/shared-module/components"

/** How often a draft's page looks for the platform's answer. */
const WAITING_POLL_MS = 15_000

const ACTIVE = "active"
const INACTIVE = "inactive"

export default function LtiPlatformPage() {
  const { t } = useTranslation(LTI_NS)
  const router = useRouter()
  const { id } = useParams<{ id: string }>()
  const path = { id }
  const statusLabel = usePlatformStatusLabel()
  const { confirm } = useDialog()
  const platform = useQuery({
    ...getLtiPlatformRegistrationOptions({ path }),
    refetchInterval: ({ state }) =>
      state.data && platformStatus(state.data.registration) === "waiting_for_platform"
        ? WAITING_POLL_MS
        : false,
  })
  const refetch = () => platform.refetch()
  const stale = useStaleRegistration(refetch)
  const linkRefusal = useStaleRegistration(refetch)
  // Starts over only when a saved value changes, so a new link or state keeps the unsaved edits.
  const form = useForm<PlatformFormValues>({ values: platformToForm(platform.data?.registration) })
  const { isDirty } = form.formState
  const showSaved = async (saved: LtiPlatformRegistration) => {
    form.reset(platformToForm(saved))
    await refetch()
  }

  // The link is a credential, so it is never cached.
  const link = useToastMutationOptions(
    { ...createLtiPlatformRegistrationLinkMutation(), gcTime: 0 },
    { notify: true, method: "POST" },
    { ...linkRefusal.options, onSuccess: refetch },
  )
  const update = useToastMutationOptions(
    updateLtiPlatformRegistrationMutation(),
    { notify: true, method: "PUT" },
    { ...stale.options, onSuccess: showSaved },
  )
  const updateDraft = useToastMutationOptions(
    updateLtiPlatformDraftMutation(),
    { notify: true, method: "PUT" },
    {
      ...stale.options,
      onSuccess: async (saved) => {
        // Saving a draft cancels its link.
        link.reset()
        await showSaved(saved)
      },
    },
  )
  const setState = useToastMutationOptions(
    setLtiPlatformRegistrationStateMutation(),
    { notify: true, method: "PUT" },
    { ...stale.options, onSuccess: refetch },
  )
  const remove = useToastMutationOptions(
    deleteLtiPlatformRegistrationMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: () => router.push(manageLtiPlatformsRoute()) },
  )

  /** An active platform gets the access token at a new address as soon as it is saved. */
  const confirmNewOrigins = async (before: string[], after: string[]) => {
    const added = addedOrigins(before, after)
    return (
      added.length === 0 ||
      (await confirm({
        title: t("registration-extra-origins"),
        message: t("registration-extra-origins-confirm", { addresses: added.join(", ") }),
        confirmLabel: t("registration-save"),
        emphasizesCancel: true,
      }))
    )
  }

  /** The account links stay, so another platform's people would be taken for those of this one. */
  const confirmSamePlatform = async (before?: string | null, after?: string | null) =>
    before === after ||
    (await confirm({
      title: t("registration-issuer-confirm-title"),
      message: t("registration-issuer-confirm", { issuer: after ?? "" }),
      confirmLabel: t("registration-save"),
      emphasizesCancel: true,
    }))

  return (
    <QueryResult query={platform}>
      {(data) => {
        const shown = data.registration
        const { updated_at } = shown
        const status = platformStatus(shown)
        const isDraft = status === "waiting_for_platform"
        const save = async (values: PlatformFormValues) => {
          if (isDraft) {
            updateDraft.mutate({ path, body: { updated_at, draft: platformToDraft(values) } })
            return
          }
          const registration = platformToPayload(values)
          if (
            (await confirmSamePlatform(shown.issuer, registration.issuer)) &&
            (shown.state !== ACTIVE ||
              (await confirmNewOrigins(shown.extra_origins, registration.extra_origins ?? [])))
          ) {
            update.mutate({ path, body: { updated_at, registration } })
          }
        }
        return (
          <div className={stackCss}>
            <h1 className={pageTitleCss}>{shown.name}</h1>
            {stale.isStale && <StaleNotice />}
            {linkRefusal.isStale && <StaleNotice message={t("registration-link-unavailable")} />}
            <RegistrationActions
              name={shown.name}
              state={shown.state}
              stateText={statusLabel(status)}
              canActivate={!isDraft}
              isPending={setState.isPending || remove.isPending}
              activationDetails={<PlatformActivationDetails platform={data} />}
              hasUnsavedChanges={isDirty}
              onActivate={() => setState.mutate({ path, body: { state: ACTIVE, updated_at } })}
              onDeactivate={() => setState.mutate({ path, body: { state: INACTIVE } })}
              deleteWarning={t("registration-delete-platform-warning")}
              onDelete={() => remove.mutate({ path })}
            />
            {isDraft ? (
              <RegistrationLinkPanel
                link={link.data}
                isCreating={link.isPending}
                onCreate={() => link.mutate({ path })}
              />
            ) : (
              <PlatformSetupValues />
            )}
            <PlatformDeployments
              platformId={id}
              deployments={data.deployments}
              onChange={refetch}
            />
            {!isDraft && (
              <PlatformConnectionCheck
                platformId={id}
                pause={data.sending_pause}
                onChecked={refetch}
              />
            )}
            <SectionCard title={t("registration-edit")}>
              {isDraft && <p>{t("registration-draft-edit-cancels")}</p>}
              <PlatformForm
                form={form}
                isDraft={isDraft}
                isSaving={update.isPending || updateDraft.isPending}
                onSubmit={save}
              />
            </SectionCard>
          </div>
        )
      }}
    </QueryResult>
  )
}
