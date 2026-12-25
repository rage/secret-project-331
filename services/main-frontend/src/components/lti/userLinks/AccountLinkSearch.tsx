"use client"

import { useQuery } from "@tanstack/react-query"
import React, { useState } from "react"
import { useForm } from "react-hook-form"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { stackCss } from "@/components/lti/styles"
import {
  findLtiLinksOptions,
  listLtiPlatformRegistrationsOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import { Button, QueryResult, Select, TextField } from "@/shared-module/components"

import AccountLinksTable from "./AccountLinksTable"

interface Lookup {
  registration_id: string
  sub: string
}

const LookupResult: React.FC<{ lookup: Lookup }> = ({ lookup }) => {
  const links = useQuery(findLtiLinksOptions({ query: lookup }))

  return (
    <QueryResult query={links} treatEmptyAsData>
      {(rows) => <AccountLinksTable links={rows} showAccount onRemoved={links.refetch} />}
    </QueryResult>
  )
}

/** The platform user id is personal data, so it stays in component state and out of the page URL. */
const AccountLinkSearch: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const platforms = useQuery(listLtiPlatformRegistrationsOptions())
  const { control, handleSubmit } = useForm<Lookup>({
    defaultValues: { registration_id: "", sub: "" },
  })
  const [lookup, setLookup] = useState<Lookup | null>(null)

  return (
    <div className={stackCss}>
      <p>{t("user-links-admin-lookup-description")}</p>
      <form
        className={stackCss}
        onSubmit={handleSubmit((fields) => setLookup({ ...fields, sub: fields.sub.trim() }))}
      >
        <Select
          name="registration_id"
          control={control}
          label={t("common-platform")}
          rules={{ required: true }}
          options={(platforms.data ?? []).map((platform) => ({
            value: platform.id,
            label: platform.name,
          }))}
        />
        <TextField
          name="sub"
          control={control}
          label={t("user-links-admin-platform-user-id")}
          rules={{ required: true }}
        />
        <div>
          <Button type="submit" variant="secondary">
            {t("user-links-admin-search")}
          </Button>
        </div>
      </form>
      {lookup && <LookupResult lookup={lookup} />}
    </div>
  )
}

export default AccountLinkSearch
