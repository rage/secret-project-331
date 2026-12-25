"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { CoursePublicationPlatform } from "@/generated/api/types.generated"
import { Button, ConfirmDialog, CopyableText, SectionCard } from "@/shared-module/components"

/** What the platforms of courses and exams have in common. */
type PublicationPlatform = Pick<
  CoursePublicationPlatform,
  "registration_id" | "name" | "state" | "grade_sync"
>

interface PlatformPublicationsProps<P extends PublicationPlatform> {
  title: string
  description: string
  /** Shown instead of the list when there are no platforms. */
  emptyText?: string
  statusWithScores: string
  targetInstructions: string
  unpublishDescription: (platformName: string) => string
  /** The value of the `target` custom parameter. */
  target: string
  platforms: P[]
  /** More about a platform, below its name and buttons. */
  renderDetails?: (platform: P) => React.ReactNode
  isPending: boolean
  onPublish: (registrationId: string, gradeSync: boolean) => void
  onUnpublish: (registrationId: string) => Promise<unknown>
}

const listClass = css`
  list-style: none;
  margin: var(--space-4) 0;
  padding: 0;
`

const platformClass = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-3) 0;
  border-top: 1px solid var(--section-card-rule);
`

const platformTextClass = css`
  flex: 1 1 20rem;
  min-width: 0;
  overflow-wrap: anywhere;

  p {
    margin: 0;
  }
`

/** Which platforms may open something, and the line that a teacher pastes on the platform. */
const PlatformPublications = <P extends PublicationPlatform>({
  title,
  description,
  emptyText,
  statusWithScores,
  targetInstructions,
  unpublishDescription,
  target,
  platforms,
  renderDetails,
  isPending,
  onPublish,
  onUnpublish,
}: PlatformPublicationsProps<P>) => {
  const { t } = useTranslation(LTI_NS)
  const [platformToUnpublish, setPlatformToUnpublish] = useState<PublicationPlatform | null>(null)
  const customParameter = `target=${target}`

  const statusOf = (platform: PublicationPlatform): string => {
    if (platform.state !== "active") {
      return t("launch-status-platform-inactive")
    }
    if (!isPublished(platform)) {
      return t("launch-status-not-published")
    }
    return platform.grade_sync ? statusWithScores : t("launch-status-published-without-scores")
  }

  return (
    <SectionCard title={title}>
      <p>{description}</p>
      {platforms.length === 0 && emptyText && <p>{emptyText}</p>}
      {platforms.length > 0 && (
        <ul className={listClass}>
          {platforms.map((platform) => (
            <li key={platform.registration_id} className={platformClass}>
              <div className={platformTextClass}>
                <strong>{platform.name}</strong>
                <p>{statusOf(platform)}</p>
              </div>
              {isPublished(platform) && (
                <>
                  <Button
                    variant="secondary"
                    size="medium"
                    disabled={isPending}
                    aria-label={`${t(platform.grade_sync ? "launch-stop-sending-scores" : "launch-send-scores")}: ${platform.name}`}
                    onClick={() => onPublish(platform.registration_id, !platform.grade_sync)}
                  >
                    {t(platform.grade_sync ? "launch-stop-sending-scores" : "launch-send-scores")}
                  </Button>
                  <Button
                    variant="secondary"
                    size="medium"
                    disabled={isPending}
                    aria-label={`${t("launch-unpublish")}: ${platform.name}`}
                    onClick={() => setPlatformToUnpublish(platform)}
                  >
                    {t("launch-unpublish")}
                  </Button>
                </>
              )}
              {!isPublished(platform) && platform.state === "active" && (
                <Button
                  variant="primary"
                  size="medium"
                  disabled={isPending}
                  aria-label={`${t("launch-publish")}: ${platform.name}`}
                  onClick={() => onPublish(platform.registration_id, true)}
                >
                  {t("launch-publish")}
                </Button>
              )}
              {renderDetails?.(platform)}
            </li>
          ))}
        </ul>
      )}
      {platforms.some((platform) => isPublished(platform)) && (
        <>
          <p>{targetInstructions}</p>
          <CopyableText value={customParameter} copyLabel={t("launch-target-copy")} />
        </>
      )}
      {platformToUnpublish && (
        <ConfirmDialog
          open
          onClose={() => setPlatformToUnpublish(null)}
          title={t("launch-unpublish-confirm-title", { platform: platformToUnpublish.name })}
          description={unpublishDescription(platformToUnpublish.name)}
          confirmLabel={t("launch-unpublish")}
          onConfirm={async () => {
            await onUnpublish(platformToUnpublish.registration_id)
            setPlatformToUnpublish(null)
          }}
        />
      )}
    </SectionCard>
  )
}

/** The backend leaves out whether scores are sent when nothing is published. */
export function isPublished(platform: PublicationPlatform): boolean {
  return platform.grade_sync !== null && platform.grade_sync !== undefined
}

export default PlatformPublications
