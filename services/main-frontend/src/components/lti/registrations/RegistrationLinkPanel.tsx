"use client"

import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiPlatformRegistrationLink } from "@/generated/api/types.generated"
import { Button, CopyableText, SectionCard } from "@/shared-module/components"

import { stackCss, startCss } from "../styles"

interface Props {
  link: LtiPlatformRegistrationLink | undefined
  isCreating: boolean
  onCreate: () => void
}

const RegistrationLinkPanel: React.FC<Props> = ({ link, isCreating, onCreate }) => {
  const { t, i18n } = useTranslation(LTI_NS)

  return (
    <SectionCard title={t("registration-link-title")}>
      <div className={stackCss}>
        <p>{t("registration-link-intro")}</p>
        <p>
          {t("registration-link-once")} {t("registration-link-replaces")}
        </p>
        {link && (
          <div>
            <CopyableText value={link.url} copyLabel={t("registration-link-copy")} />
            <p>
              {t("registration-link-expires", {
                date: new Date(link.expires_at).toLocaleString(i18n.language),
              })}
            </p>
          </div>
        )}
        <Button
          variant="primary"
          size="medium"
          className={startCss}
          disabled={isCreating}
          onClick={onCreate}
        >
          {t("registration-create-link")}
        </Button>
      </div>
    </SectionCard>
  )
}

export default RegistrationLinkPanel
