"use client"

import { css, cx } from "@emotion/css"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import { Share } from "@vectopus/atlas-icons-react"
import React, { useContext, useState } from "react"
import { useTranslation } from "react-i18next"

import {
  listOwnSubmissionSharesOptions,
  listOwnSubmissionSharesQueryKey,
  revokeSubmissionShareMutation,
} from "@/generated/api/@tanstack/react-query.generated"
import type { OwnSubmissionShare } from "@/generated/api/types.generated"
import MaskOverThisInSystemTests from "@/shared-module/common/components/system-tests/MaskOverThisInSystemTests"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import { baseTheme, fontWeights } from "@/shared-module/common/styles"
import { humanReadableDate } from "@/shared-module/common/utils/time"
import {
  Badge,
  Button,
  ConfirmDialog,
  EmptyState,
  Link,
  QueryResult,
  SENTENCE_SEPARATOR,
} from "@/shared-module/components"
import { settingsCardCss } from "@/styles/sharedStyles"

const listCss = css`
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
`

const metaCss = css`
  font-size: 0.8125rem;
  color: ${baseTheme.colors.gray[500]};
`

/** The links the student has made to share their exercise answers, with a way to remove each. */
const SharedLinksSection: React.FC = () => {
  const { t, i18n } = useTranslation()
  const loginStateContext = useContext(LoginStateContext)
  const queryClient = useQueryClient()
  const [shareToRemove, setShareToRemove] = useState<OwnSubmissionShare | null>(null)

  const sharesQuery = useQuery({
    ...listOwnSubmissionSharesOptions(),
    enabled: loginStateContext.signedIn === true,
  })
  const revokeMutation = useToastMutationOptions(
    revokeSubmissionShareMutation(),
    { notify: true, method: "DELETE" },
    {
      onSuccess: async () => {
        setShareToRemove(null)
        await queryClient.invalidateQueries({ queryKey: listOwnSubmissionSharesQueryKey() })
      },
    },
  )

  return (
    <div data-testid="shared-links-section" className={settingsCardCss}>
      <div
        className={css`
          display: flex;
          align-items: center;
          gap: 0.625rem;
          margin-bottom: 0.5rem;
        `}
      >
        <div
          className={css`
            display: flex;
            align-items: center;
            justify-content: center;
            width: 32px;
            height: 32px;
            background: ${baseTheme.colors.green[75]};
            border-radius: 6px;
            flex-shrink: 0;
          `}
        >
          <Share
            size={16}
            className={css`
              color: ${baseTheme.colors.green[700]};
            `}
          />
        </div>
        <h2
          className={css`
            font-size: 1.0625rem;
            font-weight: ${fontWeights.semibold};
            color: ${baseTheme.colors.gray[700]};
            margin: 0;
          `}
        >
          {t("user-settings-shared-links")}
        </h2>
      </div>
      <p
        className={cx(
          metaCss,
          css`
            margin: 0 0 1.25rem;
            padding-bottom: 1rem;
            border-bottom: 1px solid ${baseTheme.colors.gray[100]};
          `,
        )}
      >
        {t("shared-links-description")}
      </p>

      {loginStateContext.signedIn === true && (
        <QueryResult
          query={sharesQuery}
          emptyFallback={
            <EmptyState title={t("no-shared-links")} data-testid="shared-links-list" />
          }
        >
          {(shares) => (
            <ul
              data-testid="shared-links-list"
              className={cx(
                listCss,
                css`
                  list-style: none;
                  margin: 0;
                  padding: 0;
                `,
              )}
            >
              {shares.map((share) => (
                <li
                  key={share.share_id}
                  data-testid={`shared-link-${share.share_id}`}
                  className={css`
                    display: flex;
                    flex-wrap: wrap;
                    justify-content: space-between;
                    align-items: center;
                    gap: 0.75rem 1rem;
                    padding: 0.875rem 1rem;
                    background: ${baseTheme.colors.gray[50]};
                    border: 1px solid ${baseTheme.colors.gray[100]};
                    border-radius: 8px;
                  `}
                >
                  <div
                    className={css`
                      flex: 1 1 16rem;
                      min-width: 0;
                    `}
                  >
                    <div
                      className={css`
                        display: flex;
                        flex-wrap: wrap;
                        align-items: center;
                        gap: 0.5rem;
                        margin-bottom: 0.125rem;
                      `}
                    >
                      <Link
                        href={`/shared-submissions/${share.share_id}`}
                        className={css`
                          font-weight: 500;
                          font-size: 0.9375rem;
                          overflow-wrap: anywhere;
                        `}
                      >
                        {share.exercise_name}
                      </Link>
                      <Badge size="compact">
                        {t(share.is_graded ? "shared-link-submission" : "shared-link-copy")}
                      </Badge>
                    </div>
                    <div className={metaCss}>
                      <MaskOverThisInSystemTests useDisplayBlockAndHideOverflow>
                        {share.course_name && (
                          <>
                            {share.course_name}
                            {SENTENCE_SEPARATOR}
                          </>
                        )}
                        {t("shared-link-created-at", {
                          date: humanReadableDate(share.created_at, i18n.language),
                        })}
                      </MaskOverThisInSystemTests>
                    </div>
                  </div>
                  <Button
                    data-testid={`remove-shared-link-${share.share_id}`}
                    variant="tertiary"
                    size="small"
                    aria-label={t("shared-link-remove-button-label", {
                      exercise: share.exercise_name,
                    })}
                    onPress={() => setShareToRemove(share)}
                  >
                    {t("remove-link")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </QueryResult>
      )}

      <ConfirmDialog
        open={shareToRemove !== null}
        onClose={() => setShareToRemove(null)}
        title={t("shared-link-remove-title", { exercise: shareToRemove?.exercise_name ?? "" })}
        description={t("shared-link-remove-description")}
        confirmLabel={t("remove-link")}
        // oxlint-disable-next-line i18next/no-literal-string
        confirmTestId="shared-link-remove-confirm-button"
        isDestructive
        onConfirm={async () => {
          if (!shareToRemove) {
            return
          }
          try {
            await revokeMutation.mutateAsync({ path: { token: shareToRemove.share_id } })
          } catch {
            // The mutation's error toast shows it.
          }
        }}
      />
    </div>
  )
}

export default SharedLinksSection
