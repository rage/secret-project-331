"use client"

import { css } from "@emotion/css"
import React, { useEffect } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { useQueryParamFilters } from "@/components/credit-registration/admin/useQueryParamFilters"
import { LTI_NS } from "@/components/lti/constants"
import LtiLaunchLogSection from "@/components/lti/diagnostics/LtiLaunchLogSection"
import LtiServiceCallLogSection from "@/components/lti/diagnostics/LtiServiceCallLogSection"
import { ToggleButtonGroup, ToggleButtonGroupButton } from "@/shared-module/components"

const PARAM_VIEW = "view"
const VIEW_LAUNCHES = "launches"
const VIEW_SERVICE_CALLS = "service-calls"

const pageCss = css`
  display: grid;
  gap: var(--space-4);
`

/** The launch log and the service calls; one at a time, as both paginate through the URL. */
const LtiDiagnostics: React.FC<{ initialView: string }> = ({ initialView }) => {
  const { t } = useTranslation(LTI_NS)
  const { applyParams } = useQueryParamFilters()
  const { control, watch } = useForm({ defaultValues: { view: new Set([initialView]) } })
  const view = watch("view").has(VIEW_SERVICE_CALLS) ? VIEW_SERVICE_CALLS : VIEW_LAUNCHES

  useEffect(() => {
    if (view !== initialView) {
      // Filters of one log mean nothing to the other.
      const names = [...new URLSearchParams(window.location.search).keys()]
      applyParams({
        ...Object.fromEntries(names.map((name) => [name, undefined])),
        [PARAM_VIEW]: view,
      })
    }
  }, [view, initialView, applyParams])

  return (
    <div className={pageCss}>
      <ToggleButtonGroup name="view" control={control} label={t("diagnostics-view")}>
        <ToggleButtonGroupButton id={VIEW_LAUNCHES}>
          {t("diagnostics-launches")}
        </ToggleButtonGroupButton>
        <ToggleButtonGroupButton id={VIEW_SERVICE_CALLS}>
          {t("diagnostics-service-calls")}
        </ToggleButtonGroupButton>
      </ToggleButtonGroup>
      {view === VIEW_SERVICE_CALLS ? <LtiServiceCallLogSection /> : <LtiLaunchLogSection />}
    </div>
  )
}

export default function LtiLaunchesPage() {
  const { param } = useQueryParamFilters()
  const view = param(PARAM_VIEW) ?? VIEW_LAUNCHES
  // Remounts when Back changes the view, so the buttons follow the URL.
  return <LtiDiagnostics key={view} initialView={view} />
}
