"use client"

import React from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import { CopyableText, DescriptionList, SectionCard } from "@/shared-module/components"

interface SetupValue {
  label: string
  value: string
  hint?: string
}

/** What the admin copies into the other system. */
const SetupValuesPanel: React.FC<{ title: string; items: SetupValue[] }> = ({ title, items }) => {
  const { t } = useTranslation(LTI_NS)

  return (
    <SectionCard title={title}>
      <DescriptionList
        layout="stacked"
        items={items.map((item) => ({
          label: item.label,
          value: (
            <>
              <CopyableText
                value={item.value}
                copyLabel={t("registration-copy-value", { name: item.label })}
              />
              {item.hint && <div>{item.hint}</div>}
            </>
          ),
        }))}
      />
    </SectionCard>
  )
}

export default SetupValuesPanel
