"use client"

import { cx } from "@emotion/css"
import { useQuery } from "@tanstack/react-query"
import React, { useEffect } from "react"
import { useForm, useWatch } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import {
  addLtiToolDeploymentMutation,
  deleteLtiToolDeploymentMutation,
  getOrganizationCoursesOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import type { LtiToolDeploymentWithPlace } from "@/generated/api/types.generated"
import useAllOrganizationsQuery from "@/hooks/useAllOrganizationsQuery"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { Button, SectionCard, Select } from "@/shared-module/components"

import { plainListCss, stackCss, startCss } from "../styles"
import DeploymentRow from "./DeploymentRow"

const PLACES = { everywhere: "everywhere", organization: "organization", course: "course" } as const

interface Fields {
  place: string
  organization_id: string
  course_id: string
}

interface Props {
  toolId: string
  deployments: LtiToolDeploymentWithPlace[]
  onChange: () => unknown
}

/** Where an external tool may be used: everywhere, in an organization or in a course. */
const ToolDeployments: React.FC<Props> = ({ toolId, deployments, onChange }) => {
  const { t } = useTranslation(LTI_NS)
  const path = { id: toolId }
  const organizations = useAllOrganizationsQuery()
  const { control, handleSubmit, reset, resetField } = useForm<Fields>({
    defaultValues: { place: PLACES.organization, organization_id: "", course_id: "" },
  })
  const [place, organizationId] = useWatch({ control, name: ["place", "organization_id"] })
  // A course belongs to one organization.
  useEffect(() => resetField("course_id"), [organizationId, resetField])
  const courses = useQuery({
    ...getOrganizationCoursesOptions({
      path: { organization_id: organizationId },
      query: { page: 1, limit: 1000 },
    }),
    enabled: place === PLACES.course && organizationId !== "",
  })

  const add = useToastMutationOptions(
    addLtiToolDeploymentMutation(),
    { notify: true, method: "POST" },
    {
      onSuccess: async () => {
        reset()
        await onChange()
      },
    },
  )
  const remove = useToastMutationOptions(
    deleteLtiToolDeploymentMutation(),
    { notify: true, method: "DELETE" },
    { onSuccess: onChange },
  )

  const placeName = (deployment: LtiToolDeploymentWithPlace) => {
    if (deployment.course_id) {
      return t("registration-place-course", { name: deployment.course_name })
    }
    if (deployment.organization_id) {
      return t("registration-place-organization", { name: deployment.organization_name })
    }
    return t("registration-place-everywhere")
  }

  return (
    <SectionCard title={t("registration-deployments")}>
      <div className={stackCss}>
        <p>{t("registration-deployment-removal-note")}</p>
        {deployments.length === 0 ? (
          <p>{t("registration-no-deployments")}</p>
        ) : (
          <ul className={cx(stackCss, plainListCss)}>
            {deployments.map((deployment) => (
              <DeploymentRow
                key={deployment.id}
                name={placeName(deployment)}
                onRemove={() => remove.mutate({ path: { ...path, deployment_id: deployment.id } })}
              >
                <span>{placeName(deployment)}</span>
              </DeploymentRow>
            ))}
          </ul>
        )}
        <form
          className={stackCss}
          noValidate
          onSubmit={handleSubmit((values) =>
            add.mutate({
              path,
              body: {
                organization_id:
                  values.place === PLACES.organization ? values.organization_id : null,
                course_id: values.place === PLACES.course ? values.course_id : null,
              },
            }),
          )}
        >
          <Select
            name="place"
            control={control}
            label={t("registration-available-in")}
            options={[
              { value: PLACES.organization, label: t("registration-option-organization") },
              { value: PLACES.course, label: t("registration-option-course") },
              { value: PLACES.everywhere, label: t("registration-place-everywhere") },
            ]}
          />
          {place !== PLACES.everywhere && (
            <Select
              name="organization_id"
              control={control}
              label={t("registration-organization")}
              isRequired
              searchEnabled
              rules={{ required: t("registration-required") }}
              options={(organizations.data ?? []).map((organization) => ({
                value: organization.id,
                label: organization.name,
                textValue: organization.name,
              }))}
            />
          )}
          {place === PLACES.course && (
            <Select
              name="course_id"
              control={control}
              label={t("registration-course")}
              isRequired
              searchEnabled
              rules={{ required: t("registration-required") }}
              options={(courses.data ?? []).map((course) => ({
                value: course.id,
                label: course.name,
                textValue: course.name,
              }))}
            />
          )}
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

export default ToolDeployments
