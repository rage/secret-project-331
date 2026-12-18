"use client"

import React from "react"
import { VisuallyHidden } from "react-aria"
import type { Control } from "react-hook-form"
import { useTranslation } from "react-i18next"

import type { AdminSamePersonCheck } from "@/generated/api/types.generated"
import { formatUserName } from "@/hooks/useUserDetails"
import { manageUserRoute } from "@/shared-module/common/utils/routes"
import type { TableColumnDef } from "@/shared-module/components"
import { Checkbox, DescriptionList, Link, Notice, Table } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, TONE } from "../constants"
import { EmailAddress } from "../EmailAddress"
import SisuLinks from "../sisu/SisuLinks"
import { sisuStudentStaffUrl } from "../sisu/sisuUrls"
import { noteCss, stackedCellCss } from "../styles"
import { candidateFullName } from "./linkingCandidate"
import { LOOK_INTO_COLUMN } from "./lookIntoColumnIds"
import { confidenceLabel, samePersonReasonSentence } from "./lookIntoCopy"
import { type LookIntoFormFields, needsSamePersonJudgment } from "./lookIntoFlow"
import { pickedDetailCss } from "./lookIntoStyles"

const LINK_TEXT = "text" as const
const JUDGED_FIELD = "isJudgedSamePerson" as const

interface ComparisonRow {
  key: string
  fact: React.ReactNode
  sisuPerson: React.ReactNode
  thisAccount: React.ReactNode
  otherAccount: React.ReactNode
}

const None: React.FC = () => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  return <span className={noteCss}>{t("credit-registration-look-into-none")}</span>
}

const SisuEmails: React.FC<{ check: AdminSamePersonCheck }> = ({ check }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const person = check.sisu_person
  if (!person) {
    return <None />
  }
  if (!person.is_on_enrollment_list) {
    return <span className={noteCss}>{t("credit-registration-look-into-sisu-no-addresses")}</span>
  }
  const addresses = [
    { address: person.primary_email, label: t("credit-registration-admin-sisu-primary-email") },
    { address: person.secondary_email, label: t("credit-registration-admin-sisu-secondary-email") },
  ].filter((entry): entry is { address: string; label: string } => Boolean(entry.address))
  if (addresses.length === 0) {
    return <None />
  }
  return (
    <span className={stackedCellCss}>
      {addresses.map((entry) => (
        <span key={entry.label} className={stackedCellCss}>
          <EmailAddress address={entry.address} />
          <span className={noteCss}>{entry.label}</span>
        </span>
      ))}
    </span>
  )
}

/**
 * Whether the registration's account and the account holding a student number are one person:
 * the confidence and its reason, the Sisu person and both accounts side by side, and, under staff
 * judgment, the box the admin checks to vouch for it. Every address shows in full.
 */
const SamePersonCheck: React.FC<{
  check: AdminSamePersonCheck
  courseCode: string
  control: Control<LookIntoFormFields>
}> = ({ check, courseCode, control }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const other = check.holder?.account ?? null
  const person = check.sisu_person
  const sisuName = person ? candidateFullName(person) : ""
  const isRegistered = check.other_account_has_registered_credit
  const isBlocked = check.other_account_has_completion || isRegistered
  const completed = t("credit-registration-look-into-completed")

  const rows: ComparisonRow[] = [
    {
      key: LOOK_INTO_COLUMN.name,
      fact: t("label-name"),
      sisuPerson: person ? (
        <span className={stackedCellCss}>
          <span>{sisuName || t("credit-registration-admin-linking-candidate-no-name")}</span>
          <SisuLinks
            staffUrl={sisuStudentStaffUrl(person.sisu_person_id)}
            subject={sisuName || check.student_number}
          />
        </span>
      ) : (
        <span className={noteCss}>
          {check.study_registry_unavailable
            ? t("credit-registration-admin-linking-candidates-unavailable")
            : t("credit-registration-look-into-not-in-sisu")}
        </span>
      ),
      thisAccount: formatUserName(check.this_account) || <None />,
      otherAccount: (other && formatUserName(other)) || <None />,
    },
    {
      key: LOOK_INTO_COLUMN.email,
      fact: t("label-email"),
      sisuPerson: <SisuEmails check={check} />,
      thisAccount: <EmailAddress address={check.this_account.email} />,
      otherAccount: other ? <EmailAddress address={other.email} /> : <None />,
    },
    {
      key: LOOK_INTO_COLUMN.studentNumber,
      fact: t("label-student-number"),
      sisuPerson: check.student_number,
      thisAccount: <None />,
      otherAccount: other ? check.student_number : <None />,
    },
    {
      key: LOOK_INTO_COLUMN.completion,
      fact: t("credit-registration-look-into-completion-of", { code: courseCode }),
      sisuPerson: (
        <span className={noteCss}>{t("credit-registration-look-into-not-applicable")}</span>
      ),
      thisAccount: completed,
      otherAccount: isBlocked ? completed : <None />,
    },
  ]

  const columns: TableColumnDef<ComparisonRow>[] = [
    {
      id: LOOK_INTO_COLUMN.fact,
      header: () => (
        <VisuallyHidden>{t("credit-registration-look-into-column-fact")}</VisuallyHidden>
      ),
      meta: { isRowHeader: true },
      cell: ({ row: { original } }) => original.fact,
    },
    {
      id: LOOK_INTO_COLUMN.sisuPerson,
      header: t("credit-registration-look-into-column-sisu-person"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => original.sisuPerson,
    },
    {
      id: LOOK_INTO_COLUMN.thisAccount,
      header: t("credit-registration-look-into-column-this-account"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => original.thisAccount,
    },
    {
      id: LOOK_INTO_COLUMN.otherAccount,
      header: t("credit-registration-look-into-column-other-account"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) => original.otherAccount,
    },
  ]

  return (
    <div className={pickedDetailCss}>
      {isBlocked && (
        <Notice
          tone={TONE.WARNING}
          title={
            isRegistered
              ? t("credit-registration-look-into-registered-on-other-account", { code: courseCode })
              : t("credit-registration-look-into-blocked-title", { code: courseCode })
          }
        >
          <p>
            {isRegistered
              ? t("credit-registration-look-into-registered-on-other-account-body")
              : t("credit-registration-look-into-blocked-body")}{" "}
            {other && (
              <Link href={manageUserRoute(other.user_id)} appearance={LINK_TEXT}>
                {t("credit-registration-look-into-open-other-account")}
              </Link>
            )}
          </p>
        </Notice>
      )}
      {check.confidence && (
        <DescriptionList
          size="compact"
          items={[
            {
              label: t("credit-registration-look-into-same-person"),
              value: confidenceLabel(t, check.confidence),
              secondary: check.reason ? samePersonReasonSentence(t, check.reason) : undefined,
            },
          ]}
        />
      )}
      <Table
        caption={t("credit-registration-look-into-comparison-caption")}
        columns={columns}
        rows={rows}
        rowKey={(row) => row.key}
        rowHover={false}
      />
      {needsSamePersonJudgment(check) && (
        <div>
          <Checkbox
            name={JUDGED_FIELD}
            control={control}
            label={t("credit-registration-look-into-judge-same-person")}
          />
        </div>
      )}
    </div>
  )
}

export default SamePersonCheck
