"use client"

import { useQuery } from "@tanstack/react-query"
import React from "react"
import { useTranslation } from "react-i18next"

import { headingCss, sectionCss } from "@/components/credit-registration/styles"
import { LTI_NS } from "@/components/lti/constants"
import { getLtiLinksOfUserOptions } from "@/generated/api/@tanstack/react-query.generated"
import { QueryResult } from "@/shared-module/components"

import AccountLinksTable from "./AccountLinksTable"

/** An account's links to other platforms. For global admins. */
const UserLtiLinksSection: React.FC<{ userId: string }> = ({ userId }) => {
  const { t } = useTranslation(LTI_NS)
  const links = useQuery(getLtiLinksOfUserOptions({ path: { user_id: userId } }))

  return (
    <section className={sectionCss}>
      <h2 className={headingCss}>{t("user-links-admin-title")}</h2>
      <QueryResult query={links} treatEmptyAsData>
        {(rows) => <AccountLinksTable links={rows} onRemoved={links.refetch} />}
      </QueryResult>
    </section>
  )
}

export default UserLtiLinksSection
