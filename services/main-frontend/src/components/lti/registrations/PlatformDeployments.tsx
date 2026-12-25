"use client"

import { cx } from "@emotion/css"
import React from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import {
  addLtiPlatformDeploymentMutation,
  deleteLtiPlatformDeploymentMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiPlatformDeployment } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { Button, SectionCard, TextField } from "@/shared-module/components"

import { plainListCss, stackCss, startCss } from "../styles"
import DeploymentRow from "./DeploymentRow"
import useUrlRules from "./useUrlRules"

interface Fields {
  deployment_id: string
  name: string
}

interface Props {
  platformId: string
  deployments: LtiPlatformDeployment[]
  onChange: () => unknown
}

/** The deployments that a platform may launch from. A launch from any other is refused. */
const PlatformDeployments: React.FC<Props> = ({ platformId, deployments, onChange }) => {
  const { t } = useTranslation(LTI_NS)
  const rules = useUrlRules()
  const path = { id: platformId }
  const { control, handleSubmit, reset } = useForm<Fields>({
    defaultValues: { deployment_id: "", name: "" },
  })

  const add = useToastMutationOptions(
    addLtiPlatformDeploymentMutation(),
    { notify: true, method: "POST" },
    {
      onSuccess: async () => {
        reset()
        await onChange()
      },
    },
  )
  const remove = useToastMutationOptions(
    deleteLtiPlatformDeploymentMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: onChange },
  )

  return (
    <SectionCard title={t("registration-deployments")}>
      <div className={stackCss}>
        {deployments.length === 0 ? (
          <p>{t("registration-no-deployments")}</p>
        ) : (
          <ul className={cx(stackCss, plainListCss)}>
            {deployments.map((deployment) => (
              <DeploymentRow
                key={deployment.id}
                name={deployment.deployment_id}
                onRemove={() =>
                  remove.mutate({ path: { ...path, deployment_row_id: deployment.id } })
                }
              >
                <code className={codeValueCss}>{deployment.deployment_id}</code>
                {deployment.name && <span>{deployment.name}</span>}
              </DeploymentRow>
            ))}
          </ul>
        )}
        <form
          className={stackCss}
          noValidate
          onSubmit={handleSubmit((values) => add.mutate({ path, body: values }))}
        >
          <TextField
            name="deployment_id"
            control={control}
            label={t("registration-deployment-id")}
            isRequired
            rules={rules.text}
          />
          <TextField name="name" control={control} label={t("registration-deployment-name")} />
          <Button
            type="submit"
            variant="secondary"
            size="medium"
            className={startCss}
            disabled={add.isPending}
          >
            {t("registration-add-deployment")}
          </Button>
        </form>
      </div>
    </SectionCard>
  )
}

export default PlatformDeployments
