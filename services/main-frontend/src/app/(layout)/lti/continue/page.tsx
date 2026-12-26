"use client"

import { css } from "@emotion/css"
import { useSetAtom } from "jotai"
import { useRouter } from "next/navigation"
import React, { useContext, useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import { AuthCard, AuthCardFooterLink } from "@/components/auth/AuthCard"
import { LTI_NS } from "@/components/lti/constants"
import ErrorReference from "@/components/lti/ErrorReference"
import { LaunchError, TitledCard } from "@/components/lti/launch/LaunchCards"
import {
  ACCOUNT_CONFLICT,
  EXPIRED_LAUNCH,
  INVALID_CLAIMS,
  type LaunchRefusal,
  refusalFromUrl,
  returnUrlFromCookie,
} from "@/components/lti/launch/launchErrors"
import { withLtiEnabled } from "@/components/lti/LtiGate"
import { ltiReturnLinkAtom } from "@/components/lti/returnLink"
import { coursePathOf, ltiUnconnectedVisitAtom } from "@/components/lti/unconnectedVisit"
import { confirmLtiLink, lookAtLtiLaunch, openLtiLaunch } from "@/generated/api/sdk.generated"
import type {
  LtiContinueStep,
  LtiLinkConflict,
  LtiLinkParties,
  LtiReading,
} from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import useLogout from "@/shared-module/common/hooks/useLogout"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import useQueryParameter from "@/shared-module/common/hooks/useQueryParameter"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { ltiContinueRoute } from "@/shared-module/common/utils/ltiRoutes"
import { loginRoute, signUpRoute } from "@/shared-module/common/utils/routes"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import {
  Button,
  DescriptionList,
  ErrorNotice,
  focusProgrammatically,
  Link,
  LoadingRegion,
  Notice,
} from "@/shared-module/components"

const CONFLICT_KEYS = {
  platform_user_linked: "link-conflict-platform-user",
  account_linked: "link-conflict-account",
} as const satisfies Record<LtiLinkConflict, string>

const partiesCss = css`
  padding: var(--space-4);
  border: 1px solid var(--color-clear-400);
  border-radius: var(--surface-radius);
  background: var(--color-clear-100);
  overflow-wrap: anywhere;
`

const actionsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
`

const RefusedLaunch: React.FC<{ refusal: LaunchRefusal }> = ({ refusal }) => {
  const [backUrl, setBackUrl] = useState<string | null>(null)
  // Cookies exist only in the browser.
  useEffect(() => setBackUrl(returnUrlFromCookie()), [])
  return <LaunchError refusal={refusal} backUrl={backUrl} />
}

/**
 * Where a launch from another platform arrives: with `code` to continue it, or with `error`, `problem`
 * and `reference` when the backend refused it.
 */
const LtiContinuePage: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const code = useQueryParameter("code")
  const error = useQueryParameter("error")
  const problem = useQueryParameter("problem")
  const reference = useQueryParameter("reference")
  const { signedIn } = useContext(LoginStateContext)
  const { logout } = useLogout()

  // Kept here, because the logout remounts the launch, which would show the login card meanwhile.
  const switchAccount = useToastMutation(
    async () => {
      await logout()
      // Replaced, so that going back does not show this page still waiting.
      window.location.replace(loginRoute(ltiContinueRoute(code)))
    },
    { notify: false },
  )
  const isSwitchingAccount = switchAccount.isPending || switchAccount.isSuccess

  if (error) {
    return <RefusedLaunch refusal={refusalFromUrl(error, problem, reference)} />
  }
  if (!code) {
    return <LaunchError refusal={EXPIRED_LAUNCH} />
  }
  if (isSwitchingAccount || typeof signedIn !== "boolean") {
    return <LoadingRegion label={t("link-opening")} />
  }
  return (
    <ContinueLaunch
      key={String(signedIn)}
      code={code}
      isSignedIn={signedIn}
      onSwitchAccount={() => switchAccount.mutate()}
    />
  )
}

/**
 * Opens material that anyone may read. A button, because the tab has to remember first that nothing is
 * sent to the platform.
 */
const ReadButton: React.FC<{ reading: LtiReading; canConnect: boolean; label: string }> = ({
  reading,
  canConnect,
  label,
}) => {
  const router = useRouter()
  const setVisit = useSetAtom(ltiUnconnectedVisitAtom)
  const setReturnLink = useSetAtom(ltiReturnLinkAtom)
  return (
    <Button
      variant="secondary"
      size="medium"
      onPress={() => {
        setVisit({
          platform_name: reading.platform_name,
          course_path: coursePathOf(reading.path),
          can_connect: canConnect,
        })
        setReturnLink(reading.return_link ? { ...reading.return_link, is_signed_in: false } : null)
        router.push(reading.path)
      }}
    >
      {label}
    </Button>
  )
}

/** The launch waits while the learner logs in or signs up. */
const SignInCard: React.FC<{ code: string; reading: LtiReading | null }> = ({ code, reading }) => {
  const { t } = useTranslation(LTI_NS)
  usePageTitle(t("link-sign-in-title"))
  const returnTo = ltiContinueRoute(code)
  return (
    <AuthCard
      title={t("link-sign-in-title")}
      lede={t("link-sign-in-body")}
      footer={
        <AuthCardFooterLink prompt={t("link-sign-up-prompt")} href={signUpRoute(returnTo)}>
          {t("link-sign-up")}
        </AuthCardFooterLink>
      }
    >
      <div className={actionsCss}>
        <Link href={loginRoute(returnTo)} styledAsButton variant="primary" size="medium">
          {t("link-sign-in-button")}
        </Link>
        {reading && (
          <ReadButton reading={reading} canConnect label={t("read-without-signing-in")} />
        )}
      </div>
    </AuthCard>
  )
}

interface ContinueLaunchProps {
  code: string
  isSignedIn: boolean
  /** Logs out and asks for another account, which gets the launch. */
  onSwitchAccount: () => void
}

const ContinueLaunch: React.FC<ContinueLaunchProps> = ({ code, isSignedIn, onSwitchAccount }) => {
  const { t } = useTranslation(LTI_NS)
  const router = useRouter()
  const [step, setStep] = useState<LtiContinueStep | null>(null)
  const [openError, setOpenError] = useState<unknown>(null)
  const setUnconnectedVisit = useSetAtom(ltiUnconnectedVisitAtom)
  const hasStarted = useRef(false)
  const headingRef = useRef<HTMLHeadingElement>(null)

  // Not a query: opening can spend the code, so it must run once and never refetch.
  useEffect(() => {
    if (hasStarted.current) {
      return
    }
    hasStarted.current = true
    const look = isSignedIn ? openLtiLaunch : lookAtLtiLaunch
    look({ body: { code } }).then(setStep, setOpenError)
  }, [code, isSignedIn])

  const confirm = useToastMutation(
    (userId: string) => confirmLtiLink({ body: { code, user_id: userId } }),
    { notify: false },
    { onSuccess: setStep },
  )

  const setReturnLink = useSetAtom(ltiReturnLinkAtom)
  const opened = step?.status === "opened" ? step : null
  const returnLink = opened?.return_link ?? null
  useEffect(() => {
    if (opened === null) {
      return
    }
    // Also when there is none, so that an earlier launch's link does not stay in this tab.
    setReturnLink(returnLink && { ...returnLink, is_signed_in: true })
    setUnconnectedVisit(null)
    router.replace(opened.path)
  }, [opened, returnLink, router, setReturnLink, setUnconnectedVisit])

  // The answer to a confirmation replaces the card the learner pressed the button in.
  const hasConfirmed = confirm.isSuccess
  useEffect(() => {
    if (hasConfirmed && headingRef.current) {
      return focusProgrammatically(headingRef.current)
    }
    return undefined
  }, [hasConfirmed, step])

  if (step?.status === "sign_in") {
    return <SignInCard code={code} reading={step.reading ?? null} />
  }
  if (openError) {
    return <ErrorNotice error={openError} headingLevel={1} />
  }
  if (step === null || step.status === "opened") {
    return <LoadingRegion label={t("link-opening")} />
  }

  switch (step.status) {
    case "confirm_link":
      return (
        <TitledCard
          headingRef={headingRef}
          title={t("link-confirm-title")}
          lede={t("link-confirm-body")}
        >
          <Parties parties={step.parties} />
          {isPlatformUserUnknown(step.parties) && (
            <Notice tone="warning" title={t("link-unknown-user-title")}>
              {t("link-unknown-user-body", { platform: step.parties.platform_name })}
            </Notice>
          )}
          <Notice tone="warning" title={t("link-confirm-permanent-title")}>
            {t("link-confirm-permanent-body")}
          </Notice>
          {confirm.isError && <ErrorNotice error={confirm.error} density="compact" />}
          <div className={actionsCss}>
            <Button
              variant="primary"
              size="medium"
              isLoading={confirm.isPending}
              onPress={() => confirm.mutate(step.user_id)}
            >
              {t("link-confirm-button")}
            </Button>
            <Button
              variant="secondary"
              size="medium"
              disabled={confirm.isPending}
              onPress={onSwitchAccount}
            >
              {t("link-use-another-account")}
            </Button>
          </div>
        </TitledCard>
      )
    case "account_conflict":
      return (
        <TitledCard
          headingRef={headingRef}
          title={t("link-conflict-title")}
          lede={t(CONFLICT_KEYS[step.conflict])}
          isWarning
        >
          <Parties parties={step.parties} />
          <div className={actionsCss}>
            <Button variant="primary" size="medium" onPress={onSwitchAccount}>
              {t("link-log-out-and-switch")}
            </Button>
          </div>
          <ErrorReference errorCode={ACCOUNT_CONFLICT} referenceId={step.reference_id} />
        </TitledCard>
      )
    case "read_only": {
      const platform = step.reading.platform_name
      return (
        <TitledCard
          headingRef={headingRef}
          title={t(step.is_preview_user ? "link-preview-user-title" : "link-anonymous-title")}
          lede={t(step.is_preview_user ? "read-preview-user-body" : "read-anonymous-body", {
            platform,
          })}
        >
          <div className={actionsCss}>
            <ReadButton reading={step.reading} canConnect={false} label={t("read-material")} />
          </div>
        </TitledCard>
      )
    }
    case "anonymous":
      return (
        <TitledCard
          headingRef={headingRef}
          title={t(step.is_preview_user ? "link-preview-user-title" : "link-anonymous-title")}
          lede={t(step.is_preview_user ? "link-preview-user-body" : "link-anonymous-body")}
          isWarning
        >
          <ErrorReference errorCode={INVALID_CLAIMS} referenceId={step.reference_id} />
        </TitledCard>
      )
    case "refused":
      return <LaunchError headingRef={headingRef} refusal={step} />
  }
}

const isPlatformUserUnknown = (parties: LtiLinkParties) =>
  !parties.platform_user_name && !parties.platform_user_email

const Parties: React.FC<{ parties: LtiLinkParties }> = ({ parties }) => {
  const { t } = useTranslation(LTI_NS)
  const platformUser =
    parties.platform_user_email && !parties.platform_user_name
      ? {
          label: t("link-platform-user-email-label"),
          value: <strong>{parties.platform_user_email}</strong>,
        }
      : {
          label: t("link-platform-user-label"),
          value: parties.platform_user_name ? (
            <strong>{parties.platform_user_name}</strong>
          ) : (
            t("link-platform-user-unknown")
          ),
        }
  return (
    <div className={partiesCss}>
      <DescriptionList
        layout="stacked"
        items={[
          { label: t("common-platform"), value: parties.platform_name },
          platformUser,
          { label: t("link-account-label"), value: <strong>{parties.account_email}</strong> },
        ]}
      />
    </div>
  )
}

export default withErrorBoundary(withLtiEnabled(LtiContinuePage))
