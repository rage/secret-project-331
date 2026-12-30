"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { creditRegistrationItemRoute } from "@/shared-module/common/utils/routes"
import { Dialog, EmptyState, Link, QueryResult } from "@/shared-module/components"

import { useAdminCreditRegistration } from "../admin/adminCreditRegistrationHooks"
import { BUTTON_PRIMARY, CREDIT_REGISTRATION_NS, LINK_QUIET } from "../constants"
import RegistrationSisuPanel from "./RegistrationSisuPanel"
import { sisuCauseText } from "./sisuCopy"
import { BUTTON_MEDIUM, DIALOG_WIDE, EMPTY_INLINE } from "./sisuDisplay"
import { courseSisuSetupHref } from "./sisuUrls"

const footerCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3) var(--space-4);
  width: 100%;
`

/** Loads only while open: the panel needs the registration's full details. */
const SisuDataBody: React.FC<{ registrationId: string }> = ({ registrationId }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const detailsQuery = useAdminCreditRegistration(registrationId)
  return (
    <QueryResult query={detailsQuery}>
      {(details) =>
        details.sisu_setup ? (
          <RegistrationSisuPanel setup={details.sisu_setup} registration={details.registration} />
        ) : (
          <EmptyState layout={EMPTY_INLINE} title={t("credit-registration-sisu-no-setup-stored")} />
        )
      }
    </QueryResult>
  )
}

/** A Needs attention row's Sisu panel in a dialog, to judge the row without leaving the queue. */
const SisuDataDialog: React.FC<{
  item: CreditRegistrationAttentionItem
  open: boolean
  onClose: () => void
}> = ({ item, open, onClose }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const code = item.uh_course_code
  const name = formatUserName(item) || t("missing-name")
  return (
    <Dialog
      open={open}
      onClose={onClose}
      size={DIALOG_WIDE}
      title={
        code
          ? t("credit-registration-sisu-data-title", { name, code })
          : t("credit-registration-sisu-data-title-no-code", { name })
      }
      description={item.sisu_cause ? sisuCauseText(t, item.sisu_cause) : undefined}
      footer={
        <div className={footerCss}>
          {code ? (
            <Link
              href={courseSisuSetupHref(item.course_or_target_id, code)}
              appearance={LINK_QUIET}
              prefetch={false}
            >
              {t("credit-registration-sisu-setup-for", { code })}
            </Link>
          ) : (
            <span />
          )}
          <Link
            href={creditRegistrationItemRoute(item.credit_registration_id)}
            styledAsButton
            variant={BUTTON_PRIMARY}
            size={BUTTON_MEDIUM}
            prefetch={false}
          >
            {t("credit-registration-sisu-open-registration")}
          </Link>
        </div>
      }
    >
      {open && <SisuDataBody registrationId={item.credit_registration_id} />}
    </Dialog>
  )
}

export default SisuDataDialog
