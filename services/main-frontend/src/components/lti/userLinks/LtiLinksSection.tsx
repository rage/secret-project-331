"use client"

import { css } from "@emotion/css"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import { LinkChain } from "@vectopus/atlas-icons-react"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import {
  getOwnLtiLinksOptions,
  getOwnLtiLinksQueryKey,
  removeOwnLtiLinkMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { OwnLtiLink } from "@/generated/api/types.generated"
import MaskOverThisInSystemTests from "@/shared-module/common/components/system-tests/MaskOverThisInSystemTests"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { baseTheme, fontWeights } from "@/shared-module/common/styles"
import { dateToString } from "@/shared-module/common/utils/time"
import { Button, ConfirmDialog, ErrorNotice, SENTENCE_SEPARATOR } from "@/shared-module/components"
import { settingsCardCss } from "@/styles/sharedStyles"

const headerCss = css`
  display: flex;
  align-items: center;
  gap: 0.625rem;
  margin-bottom: 0.5rem;
`

const iconCss = css`
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  background: ${baseTheme.colors.green[75]};
  border-radius: 6px;
  flex-shrink: 0;
  color: ${baseTheme.colors.green[700]};
`

const titleCss = css`
  font-size: 1.0625rem;
  font-weight: ${fontWeights.semibold};
  color: ${baseTheme.colors.gray[700]};
  margin: 0;
`

const metaCss = css`
  font-size: 0.8125rem;
  color: ${baseTheme.colors.gray[500]};
`

const descriptionCss = css`
  margin: 0 0 1.25rem;
  padding-bottom: 1rem;
  border-bottom: 1px solid ${baseTheme.colors.gray[100]};
  font-size: 0.8125rem;
  color: ${baseTheme.colors.gray[500]};
`

const listCss = css`
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  list-style: none;
  margin: 0;
  padding: 0;
`

const itemCss = css`
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 0.75rem 1rem;
  padding: 0.875rem 1rem;
  background: ${baseTheme.colors.gray[50]};
  border: 1px solid ${baseTheme.colors.gray[100]};
  border-radius: 8px;
`

const itemTextCss = css`
  flex: 1 1 16rem;
  min-width: 0;
`

const nameCss = css`
  font-weight: 500;
  color: ${baseTheme.colors.gray[700]};
  font-size: 0.9375rem;
  overflow-wrap: anywhere;
`

/** The platforms linked to the account. Hidden without any, because most users never have one. */
const LtiLinksSection: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const queryClient = useQueryClient()
  const [linkToRemove, setLinkToRemove] = useState<OwnLtiLink | null>(null)

  const linksQuery = useQuery(getOwnLtiLinksOptions())
  const removeMutation = useToastMutationOptions(
    removeOwnLtiLinkMutation(),
    { notify: true, method: "DELETE" },
    {
      onSuccess: async () => {
        setLinkToRemove(null)
        await queryClient.invalidateQueries({ queryKey: getOwnLtiLinksQueryKey() })
      },
    },
  )

  if (linksQuery.isError) {
    return <ErrorNotice error={linksQuery.error} />
  }
  if (!linksQuery.data || linksQuery.data.length === 0) {
    return null
  }

  return (
    <div data-testid="lti-links-section" className={settingsCardCss}>
      <div className={headerCss}>
        <div className={iconCss}>
          <LinkChain size={16} />
        </div>
        <h2 className={titleCss}>{t("link-settings-title")}</h2>
      </div>
      <p className={descriptionCss}>{t("link-settings-description")}</p>

      <ul className={listCss}>
        {linksQuery.data.map((link) => (
          <li key={link.id} className={itemCss}>
            <div className={itemTextCss}>
              <div className={nameCss}>{link.platform_name}</div>
              <div className={metaCss}>
                <MaskOverThisInSystemTests useDisplayBlockAndHideOverflow>
                  {t("link-settings-connected-at", { time: dateToString(link.created_at) })}
                  {SENTENCE_SEPARATOR}
                  {t("link-settings-last-used-at", { time: dateToString(link.last_used_at) })}
                </MaskOverThisInSystemTests>
              </div>
              {link.is_locked && <div className={metaCss}>{t("link-settings-locked")}</div>}
            </div>
            {!link.is_locked && (
              <Button
                variant="tertiary"
                size="small"
                aria-label={t("link-settings-remove-label", { platform: link.platform_name })}
                onPress={() => setLinkToRemove(link)}
              >
                {t("link-settings-remove")}
              </Button>
            )}
          </li>
        ))}
      </ul>

      <ConfirmDialog
        open={linkToRemove !== null}
        onClose={() => setLinkToRemove(null)}
        title={t("link-settings-remove-title", { platform: linkToRemove?.platform_name ?? "" })}
        description={t("link-settings-remove-description")}
        confirmLabel={t("link-settings-remove")}
        // oxlint-disable-next-line i18next/no-literal-string
        confirmTestId="lti-link-remove-confirm-button"
        isDestructive
        onConfirm={async () => {
          if (!linkToRemove) {
            return
          }
          try {
            await removeMutation.mutateAsync({ path: { link_id: linkToRemove.id } })
          } catch {
            // The mutation's error toast shows it.
          }
        }}
      />
    </div>
  )
}

export default LtiLinksSection
