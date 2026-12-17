"use client"

import React, { useState } from "react"
import { useTranslation } from "react-i18next"

import type { AdminLinkingCandidate } from "@/generated/api/types.generated"
import { useTableRowVirtualizer } from "@/hooks/useTableRowVirtualizer"
import type { TableColumnDef } from "@/shared-module/components"
import { Button, DescriptionList, Table } from "@/shared-module/components"

import { CREDIT_REGISTRATION_NS, LINK_QUIET, SINGLE_SELECTION } from "../constants"
import { EmailAddress } from "../EmailAddress"
import SisuLinks from "../sisu/SisuLinks"
import { sisuStudentStaffUrl } from "../sisu/sisuUrls"
import { noteCss, stackedCellCss } from "../styles"
import { ZonedTimestamp } from "../ZonedTimestamp"
import { linkingSimilarityLabel } from "./adminCreditRegistrationCopy"
import { candidateName } from "./linkingCandidate"
import { LOOK_INTO_COLUMN } from "./lookIntoColumnIds"
import type { PersonAnswer } from "./lookIntoFlow"
import { candidatePick, NOBODY } from "./lookIntoFlow"
import PickerNoneOption from "./PickerNoneOption"

/** How many of the closest matches show before "Show all". */
export const CANDIDATE_PREVIEW_COUNT = 5

const NOBODY_OPTION = "look-into-nobody"

const AccountCell: React.FC<{ candidate: AdminLinkingCandidate }> = ({ candidate }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const linked = candidate.linked_account
  if (linked) {
    return (
      <span className={stackedCellCss}>
        <span>
          {linked.is_this_account
            ? t("credit-registration-look-into-linked-to-this-account")
            : t("credit-registration-look-into-linked")}
        </span>
        {!linked.is_this_account && linked.email && (
          <span className={noteCss}>
            <EmailAddress address={linked.email} />
          </span>
        )}
      </span>
    )
  }
  return (
    <span className={stackedCellCss}>
      <span>{t("credit-registration-admin-not-linked")}</span>
      {candidate.linking_emails_for_course > 0 && (
        <span className={noteCss}>
          {t("credit-registration-admin-linking-candidate-emails", {
            count: candidate.linking_emails_for_course,
          })}
        </span>
      )}
    </span>
  )
}

/**
 * Step 1's choice: a person on the enrollment list, closest match first, or nobody there. The
 * table and the "nobody" radio are one choice; picking either clears the other.
 */
const EnrollmentListPicker: React.FC<{
  candidates: readonly AdminLinkingCandidate[]
  value: PersonAnswer | null
  onChange: (answer: PersonAnswer) => void
  /** Names the table for assistive tech; the same words as the section heading above it. */
  caption: string
  /** Shown under "Nobody on the list is this student" while it is picked. */
  nobodyContent: React.ReactNode
}> = ({ candidates, value, onChange, caption, nobodyContent }) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const [isAllShown, setIsAllShown] = useState(false)
  const hasMatches = candidates.some((candidate) => candidate.similarities.length > 0)
  const pickedNumber = value?.kind === "candidate" ? value.candidate.student_number : null
  const previewCount = hasMatches ? CANDIDATE_PREVIEW_COUNT : 0
  const shown = isAllShown
    ? [...candidates]
    : candidates.filter(
        (candidate, index) => index < previewCount || candidate.student_number === pickedNumber,
      )
  const hiddenCount = candidates.length - shown.length

  const columns: TableColumnDef<AdminLinkingCandidate>[] = [
    {
      id: LOOK_INTO_COLUMN.person,
      header: t("credit-registration-look-into-column-name-and-number"),
      cell: ({ row: { original } }) => (
        <span className={stackedCellCss}>
          <span>{candidateName(t, original)}</span>
          <span>{original.student_number}</span>
        </span>
      ),
    },
    {
      id: LOOK_INTO_COLUMN.sisuEmail,
      header: t("credit-registration-look-into-column-email-in-sisu"),
      meta: { breakAnywhere: true },
      cell: ({ row: { original } }) =>
        original.email ? (
          <EmailAddress address={original.email} />
        ) : (
          <span className={noteCss}>
            {t("credit-registration-admin-linking-candidate-no-address")}
          </span>
        ),
    },
    {
      id: LOOK_INTO_COLUMN.matches,
      header: t("credit-registration-look-into-column-matches"),
      meta: { nowrap: true },
      cell: ({ row: { original } }) =>
        original.similarities.length > 0 ? (
          <span className={stackedCellCss}>
            {original.similarities.map((similarity) => (
              <span key={similarity}>{linkingSimilarityLabel(t, similarity)}</span>
            ))}
          </span>
        ) : (
          <span className={noteCss}>{t("credit-registration-look-into-none")}</span>
        ),
    },
    {
      id: LOOK_INTO_COLUMN.enrolled,
      header: t("credit-registration-look-into-column-enrolled"),
      cell: ({ row: { original } }) =>
        original.enrolled_at ? (
          <ZonedTimestamp at={original.enrolled_at} />
        ) : (
          <span className={noteCss}>
            {t("credit-registration-admin-linking-candidate-enrolment-time-unknown")}
          </span>
        ),
    },
    {
      id: LOOK_INTO_COLUMN.account,
      header: t("credit-registration-admin-column-account"),
      cell: ({ row: { original } }) => <AccountCell candidate={original} />,
    },
    {
      id: LOOK_INTO_COLUMN.sisu,
      header: t("credit-registration-look-into-column-sisu"),
      meta: { nowrap: true },
      cell: ({ row: { original } }) => (
        <SisuLinks
          staffUrl={sisuStudentStaffUrl(original.sisu_person_id)}
          subject={candidateName(t, original)}
        />
      ),
    },
  ]

  return (
    <div>
      {shown.length > 0 ? (
        <Table
          caption={caption}
          columns={columns}
          rows={shown}
          rowKey={(candidate) => candidate.student_number}
          useRowVirtualizer={useTableRowVirtualizer}
          selection={{
            mode: SINGLE_SELECTION,
            selectedKeys: pickedNumber === null ? [] : [pickedNumber],
            onChange: (keys) => {
              const key = [...keys][0]
              const candidate = candidates.find((each) => each.student_number === key)
              if (candidate) {
                onChange(candidatePick(candidate))
              }
            },
            rowLabel: (candidate) => candidateName(t, candidate),
          }}
        />
      ) : (
        <DescriptionList
          items={[
            {
              label: t("credit-registration-look-into-on-the-list"),
              value: t("credit-registration-look-into-people", { count: candidates.length }),
            },
            {
              label: t("credit-registration-look-into-match-this-account"),
              value: t("credit-registration-look-into-nobody"),
            },
          ]}
        />
      )}
      {hiddenCount > 0 && (
        <Button variant="link" appearance={LINK_QUIET} onPress={() => setIsAllShown(true)}>
          {t("credit-registration-look-into-show-all", { count: candidates.length })}
        </Button>
      )}
      <PickerNoneOption
        name={NOBODY_OPTION}
        label={t("credit-registration-look-into-nobody-on-the-list")}
        description={t("credit-registration-look-into-nobody-on-the-list-description")}
        isPicked={value?.kind === "nobody"}
        onPick={() => onChange(NOBODY)}
      >
        {nobodyContent}
      </PickerNoneOption>
    </div>
  )
}

export default EnrollmentListPicker
