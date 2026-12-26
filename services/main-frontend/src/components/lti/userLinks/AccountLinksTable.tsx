"use client"

import { css } from "@emotion/css"
import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import { stackCss } from "@/components/lti/styles"
import { removeLtiLinkOfUserMutation } from "@/generated/api/@tanstack/react-query.generated"
import type { LtiUserLinkWithPlatform } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import useUserInfo from "@/shared-module/common/hooks/useUserInfo"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import {
  Badge,
  Button,
  ConfirmDialog,
  DescriptionList,
  Link,
  Table,
} from "@/shared-module/components"

const COLUMN_ID = {
  PLATFORM: "platform",
  SUB: "sub",
  ACCOUNT: "account",
  LINKED: "linked",
  USED: "used",
  REMOVE: "remove",
} as const

const emailCss = css`
  display: block;
  overflow-wrap: anywhere;
`

const accountName = (link: LtiUserLinkWithPlatform) =>
  formatUserName({ first_name: link.account_first_name, last_name: link.account_last_name })

/** The name and email address, or the id of an account that no longer has them. */
const accountLabel = (link: LtiUserLinkWithPlatform) =>
  [accountName(link), link.account_email].filter(Boolean).join(", ") || link.user_id

interface AccountLinksTableProps {
  links: LtiUserLinkWithPlatform[]
  /** Off on an account's own page. */
  showAccount?: boolean
  onRemoved: () => Promise<unknown>
}

/** Links between accounts and platforms' users, which an admin can remove. */
const AccountLinksTable: React.FC<AccountLinksTableProps> = ({ links, showAccount, onRemoved }) => {
  const { t } = useTranslation(LTI_NS)
  const ownUserId = useUserInfo().data?.user_id
  const [linkToRemove, setLinkToRemove] = useState<LtiUserLinkWithPlatform | null>(null)
  const removeMutation = useToastMutationOptions(
    removeLtiLinkOfUserMutation(),
    { notify: true, method: "DELETE" },
    {
      onSettled: async () => {
        setLinkToRemove(null)
        await onRemoved()
      },
    },
  )

  const accountColumn = {
    id: COLUMN_ID.ACCOUNT,
    header: t("user-links-admin-account"),
    cell: ({ row: { original } }: { row: { original: LtiUserLinkWithPlatform } }) =>
      // A deleted account has no page.
      original.is_account_deleted ? (
        <>
          {original.user_id} <Badge tone="neutral">{t("user-links-admin-account-deleted")}</Badge>
        </>
      ) : (
        <>
          <Link href={manageUserRoute(original.user_id)} prefetch={false}>
            {accountName(original) || original.account_email || original.user_id}
          </Link>
          {accountName(original) && <span className={emailCss}>{original.account_email}</span>}
        </>
      ),
  }

  return (
    <>
      <Table
        caption={t("user-links-admin-live-links")}
        responsive="stack"
        rows={links}
        rowKey={(row) => row.id}
        emptyState={t("user-links-admin-no-live-links")}
        columns={[
          {
            id: COLUMN_ID.PLATFORM,
            header: t("common-platform"),
            cell: ({ row: { original } }) => original.platform_name,
          },
          {
            id: COLUMN_ID.SUB,
            header: t("user-links-admin-platform-user-id"),
            cell: ({ row: { original } }) => <code className={codeValueCss}>{original.sub}</code>,
          },
          ...(showAccount ? [accountColumn] : []),
          {
            id: COLUMN_ID.LINKED,
            header: t("user-links-admin-linked-at"),
            cell: ({ row: { original } }) => <ZonedTimestamp at={original.created_at} />,
          },
          {
            id: COLUMN_ID.USED,
            header: t("user-links-admin-last-used"),
            cell: ({ row: { original } }) => <ZonedTimestamp at={original.last_used_at} />,
          },
          {
            id: COLUMN_ID.REMOVE,
            header: t("user-links-admin-remove"),
            cell: ({ row: { original } }) => (
              <Button variant="tertiary" size="small" onPress={() => setLinkToRemove(original)}>
                {t("user-links-admin-remove")}
              </Button>
            ),
          },
        ]}
      />
      <ConfirmDialog
        open={linkToRemove !== null}
        onClose={() => setLinkToRemove(null)}
        title={t("user-links-admin-remove-title", {
          platform: linkToRemove?.platform_name ?? "",
        })}
        description={
          linkToRemove && (
            <div className={stackCss}>
              <DescriptionList
                layout="stacked"
                size="compact"
                items={[
                  { label: t("user-links-admin-account"), value: accountLabel(linkToRemove) },
                  { label: t("user-links-admin-platform-user-id"), value: linkToRemove.sub },
                ]}
              />
              {/* The server treats an admin's removal of their own link as the owner's. */}
              {linkToRemove.user_id === ownUserId ? (
                <p>{t("user-links-admin-remove-own-link")}</p>
              ) : (
                <>
                  <p>{t("user-links-admin-remove-can-relink")}</p>
                  {!linkToRemove.is_account_deleted && (
                    <p>{t("user-links-admin-old-account-scores")}</p>
                  )}
                </>
              )}
            </div>
          )
        }
        confirmLabel={t("user-links-admin-remove")}
        isDestructive
        onConfirm={async () => {
          if (!linkToRemove) {
            return
          }
          try {
            await removeMutation.mutateAsync({
              path: { user_id: linkToRemove.user_id, link_id: linkToRemove.id },
            })
          } catch {
            // The mutation's error toast shows it.
          }
        }}
      />
    </>
  )
}

export default AccountLinksTable
