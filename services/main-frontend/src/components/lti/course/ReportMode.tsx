"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { setCourseLtiReportModeMutation } from "@/generated/api/@tanstack/react-query.generated"
import type { CoursePublicationPlatform, LtiReportMode } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { Button, ConfirmDialog, Radio, RadioGroup } from "@/shared-module/components"

const POINTS: LtiReportMode = "points"

const MODES = {
  points: { label: "report-mode-points", description: "report-mode-points-description" },
  completion: {
    label: "report-mode-completion",
    description: "report-mode-completion-description",
  },
  grade: { label: "report-mode-grade", description: "report-mode-grade-description" },
} as const satisfies Record<LtiReportMode, { label: string; description: string }>

const lineClass = css`
  flex-basis: 100%;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
`

interface ReportModeProps {
  courseId: string
  platform: CoursePublicationPlatform
  /** The most scores that are sent to one platform in a minute. */
  scoresPerMinute: number
  onChange: () => Promise<void>
}

/** What links to the whole course report to the platform. Changing it sends every score again. */
const ReportMode: React.FC<ReportModeProps> = ({ platform, ...rest }) => {
  const { t } = useTranslation(LTI_NS)
  const [isChanging, setIsChanging] = useState(false)
  return (
    <div className={lineClass}>
      <span>
        {t("report-mode-title")}: {t(MODES[platform.report_mode ?? POINTS].label)}
      </span>
      <Button
        variant="secondary"
        size="medium"
        aria-label={`${t("report-mode-change")}: ${platform.name}`}
        onClick={() => setIsChanging(true)}
      >
        {t("report-mode-change")}
      </Button>
      {isChanging && (
        <ChangeDialog platform={platform} onClose={() => setIsChanging(false)} {...rest} />
      )}
    </div>
  )
}

const ChangeDialog: React.FC<ReportModeProps & { onClose: () => void }> = ({
  courseId,
  platform,
  scoresPerMinute,
  onChange,
  onClose,
}) => {
  const { t } = useTranslation(LTI_NS)
  const current = platform.report_mode ?? POINTS
  const { control, watch } = useForm<{ mode: LtiReportMode }>({ defaultValues: { mode: current } })
  const mode = watch("mode")
  const change = useToastMutationOptions(
    setCourseLtiReportModeMutation(),
    { notify: true, method: "PUT" },
    { onSuccess: onChange },
  )

  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title={t("report-mode-confirm-title", { platform: platform.name })}
      description={
        <>
          <RadioGroup name="mode" control={control} label={t("report-mode-title")}>
            {(Object.keys(MODES) as LtiReportMode[]).map((option) => (
              <Radio
                key={option}
                value={option}
                label={t(MODES[option].label)}
                description={t(MODES[option].description)}
              />
            ))}
          </RadioGroup>
          {mode !== current && (
            <>
              <p>
                {t("report-mode-confirm-description", {
                  mode: t(MODES[mode].label),
                  learners: platform.learner_count,
                  minutes: Math.max(1, Math.ceil(platform.learner_count / scoresPerMinute)),
                })}
              </p>
              <p>{t("report-mode-confirm-maximum")}</p>
            </>
          )}
        </>
      }
      confirmLabel={t("report-mode-change")}
      isConfirmDisabled={mode === current}
      onConfirm={async () => {
        await change.mutateAsync({
          path: { course_id: courseId, registration_id: platform.registration_id },
          body: { report_mode: mode },
        })
        onClose()
      }}
    />
  )
}

export default ReportMode
