"use client"

import { css } from "@emotion/css"
import React, { useId, useState } from "react"
import { Trans, useTranslation } from "react-i18next"

import type { SisuCheckDefinition, SisuCodeSetup } from "@/generated/api/types.generated"
import {
  Badge,
  Button,
  DescriptionList,
  EmptyState,
  Link,
  Notice,
  RelativeTime,
  SectionCard,
} from "@/shared-module/components"

import { unitConfigurationHref } from "../admin/adminLinks"
import { CREDIT_REGISTRATION_NS, LINK_QUIET, TIME_IN_TITLE, TONE } from "../constants"
import { noteCss } from "../styles"
import ChecksSection from "./ChecksSection"
import RawSisuDataDialog from "./RawSisuDataDialog"
import RealisationsSection from "./RealisationsSection"
import type { SisuSetupState } from "./sisuCopy"
import { BUTTON_LINK, EMPTY_INLINE, LIST_COMPACT } from "./sisuDisplay"
import { codeSetupState } from "./sisuStatus"
import { sisuSetupAnchorId } from "./sisuUrls"
import VersionsSection from "./VersionsSection"

const titleAsideCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2) var(--space-3);
`

/** When the code was last checked, or tried, and when it is checked next. */
const CheckTimes: React.FC<{ setup: SisuCodeSetup; state: SisuSetupState }> = ({
  setup,
  state,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const check = setup.check
  if (state.kind === "could_not_check") {
    return (
      <Trans
        t={t}
        i18nKey="credit-registration-sisu-last-tried"
        components={{
          tried: <RelativeTime at={check?.last_attempted_at} absoluteTime={TIME_IN_TITLE} />,
          next: (
            <RelativeTime
              at={check?.retry_not_before ?? setup.next_check_at}
              absoluteTime={TIME_IN_TITLE}
            />
          ),
        }}
      />
    )
  }
  if (!check?.checked_at) {
    return <>{t("credit-registration-sisu-not-checked")}</>
  }
  const checked = <RelativeTime at={check.checked_at} absoluteTime={TIME_IN_TITLE} />
  return setup.next_check_at ? (
    <Trans
      t={t}
      i18nKey="credit-registration-sisu-checked-next"
      components={{
        checked,
        next: <RelativeTime at={setup.next_check_at} absoluteTime={TIME_IN_TITLE} />,
      }}
    />
  ) : (
    <Trans t={t} i18nKey="credit-registration-sisu-checked" components={{ checked }} />
  )
}

interface SisuCodeCardProps {
  setup: SisuCodeSetup
  checks: SisuCheckDefinition[]
  /** The modules that carry the code, joined for display. */
  moduleName: string | null
  /** For the module settings link of a code Sisu does not have; `null` for a mooc.fi target. */
  courseId: string | null | undefined
  /** A check a link points at: its row opens. */
  openCheckId: string | null
}

/**
 * One course code's Sisu setup on the admin course page: how the last check went, the checks, the
 * realisations our students use and the stored course unit versions.
 */
const SisuCodeCard: React.FC<SisuCodeCardProps> = ({
  setup,
  checks,
  moduleName,
  courseId,
  openCheckId,
}) => {
  const { t } = useTranslation(CREDIT_REGISTRATION_NS)
  const headingId = useId()
  const [isRawOpen, setIsRawOpen] = useState(false)
  const code = setup.course_code
  const check = setup.check
  const state = codeSetupState(setup)

  return (
    <SectionCard
      id={sisuSetupAnchorId(code)}
      title={code}
      titleId={headingId}
      titleAside={
        <span className={titleAsideCss}>
          {moduleName && <span className={noteCss}>{moduleName}</span>}
          {state.kind === "problems" && (
            <Badge tone={TONE.WARNING}>
              {t("credit-registration-sisu-problem-count", { count: state.count })}
            </Badge>
          )}
        </span>
      }
      meta={<CheckTimes setup={setup} state={state} />}
      actions={
        state.kind === "not_in_sisu" || state.kind === "not_checked" ? null : (
          <Button
            variant={BUTTON_LINK}
            appearance={LINK_QUIET}
            size="small"
            onClick={() => setIsRawOpen(true)}
          >
            {t("credit-registration-sisu-raw-data")}
          </Button>
        )
      }
    >
      {state.kind === "not_in_sisu" ? (
        <EmptyState
          layout={EMPTY_INLINE}
          title={
            <Trans
              t={t}
              i18nKey="credit-registration-sisu-not-in-sisu-sentence"
              values={{ code }}
              components={{ settings: <Link href={unitConfigurationHref(courseId)} /> }}
            />
          }
        />
      ) : (
        <>
          {state.kind === "could_not_check" && (
            <Notice
              tone={TONE.DANGER}
              title={t("credit-registration-sisu-could-not-check-code", { code })}
            >
              <DescriptionList
                size={LIST_COMPACT}
                items={[
                  {
                    label: t("credit-registration-sisu-error"),
                    value: check?.last_error ?? t("credit-registration-sisu-not-known"),
                  },
                  {
                    label: t("credit-registration-sisu-failures-in-a-row"),
                    value: check?.consecutive_failures ?? 0,
                  },
                  {
                    label: t("credit-registration-sisu-shown-below"),
                    value: check?.checked_at ? (
                      <Trans
                        t={t}
                        i18nKey="credit-registration-sisu-shown-below-last-good"
                        components={{
                          checked: (
                            <RelativeTime at={check.checked_at} absoluteTime={TIME_IN_TITLE} />
                          ),
                        }}
                      />
                    ) : (
                      t("credit-registration-sisu-shown-below-nothing")
                    ),
                  },
                ]}
              />
            </Notice>
          )}
          {/* Without a completed check there are no findings, and every check would read as passed. */}
          {check?.checked_at && (
            <ChecksSection
              setup={setup}
              checks={checks}
              moduleName={moduleName}
              openCheckId={openCheckId}
            />
          )}
          <RealisationsSection realisations={setup.tracked_realisations} code={code} />
          <VersionsSection versions={setup.versions} />
          <RawSisuDataDialog
            open={isRawOpen}
            onClose={() => setIsRawOpen(false)}
            courseCode={code}
            check={check}
          />
        </>
      )}
    </SectionCard>
  )
}

export default SisuCodeCard
