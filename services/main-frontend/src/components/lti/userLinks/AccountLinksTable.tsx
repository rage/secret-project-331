"use client"

import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import { codeValueCss } from "@/components/credit-registration/styles"
import { ZonedTimestamp } from "@/components/credit-registration/ZonedTimestamp"
import { LTI_NS } from "@/components/lti/constants"
import { removeLtiLinkOfUserMutation } from "@/generated/api/@tanstack/react-query.generated"
import type { LtiUserLinkWithPlatform } from "@/generated/api/types.generated"
import useToastMutationOptions from "@/shared-module/common/hooks/useToastMutationOptions"
import useUserInfo from "@/shared-module/common/hooks/useUserInfo"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import { Badge, Button, ConfirmDialog, Link, Table } from "@/shared-module/components"

const COLUMN_ID = {
  PLATFORM: "platform",
  SUB: "sub",
  ACCOUNT: "account",
  LINKED: "linked",
  USED: "used",
  REMOVE: "remove",
} as const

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
        <Link href={manageUserRoute(original.user_id)} prefetch={false}>
          {original.user_id}
        </Link>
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
          // The server treats an admin's removal of their own link as the owner's.
          linkToRemove?.user_id === ownUserId ? (
            <p>{t("user-links-admin-remove-own-link")}</p>
          ) : (
            <>
              <p>{t("user-links-admin-remove-can-relink")}</p>
              {!linkToRemove?.is_account_deleted && (
                <p>{t("user-links-admin-old-account-scores")}</p>
              )}
            </>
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
