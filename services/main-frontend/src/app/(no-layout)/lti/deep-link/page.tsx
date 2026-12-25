"use client"

import { css } from "@emotion/css"
import React, { useContext, useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

import RootNotFound from "@/app/not-found"
import { LTI_NS } from "@/components/lti/constants"
import { LaunchError, TitledCard } from "@/components/lti/launch/LaunchCards"
import { EXPIRED_LAUNCH } from "@/components/lti/launch/launchErrors"
import { withLtiEnabled } from "@/components/lti/LtiGate"
import { type OpenCourse, PickerForm } from "@/components/lti/picker/PickerForm"
import { openLtiPicker, openLtiPickerCourse, submitLtiPicker } from "@/generated/api/sdk.generated"
import type {
  LtiPickerOpening,
  LtiPickerSubmission,
  PickedLtiItem,
} from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import useQueryParameter from "@/shared-module/common/hooks/useQueryParameter"
import useToastMutation from "@/shared-module/common/hooks/useToastMutation"
import { ltiDeepLinkRoute } from "@/shared-module/common/utils/ltiRoutes"
import { loginRoute } from "@/shared-module/common/utils/routes"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { ErrorNotice, focusProgrammatically, Link, LoadingRegion } from "@/shared-module/components"

import { connectToRelay, type HandOverResult, type PickerRelay, submitHere } from "./pickerRelay"

const LOST: HandOverResult = "lost"
/**
 * `unreachable` if the relay was gone before anything was submitted, `leaving` if this window goes on to
 * the platform.
 */
type SubmissionStatus = HandOverResult | "unreachable" | "leaving"
const UNREACHABLE: SubmissionStatus = "unreachable"
const LEAVING: SubmissionStatus = "leaving"
type SubmissionResult =
  | { status: SubmissionStatus }
  | Extract<LtiPickerSubmission, { status: "refused" }>

interface Choice {
  /** Only the relay in the platform's frame can hand the choice over. */
  fromFrame: boolean
  items: PickedLtiItem[]
}

const mainCss = css`
  padding: var(--space-4);
`

/**
 * Where a teacher whom a platform sent here chooses what to add there. Always a window of its own; the
 * platform's frame only has the backend's relay page.
 */
const LtiDeepLinkPage: React.FC = () => {
  const { t } = useTranslation(LTI_NS)
  const code = useQueryParameter("code")
  const loginState = useContext(LoginStateContext)

  let content: React.ReactNode
  if (!code) {
    content = <LaunchError refusal={EXPIRED_LAUNCH} />
  } else if (loginState.signedIn === true) {
    content = <Picker code={code} />
  } else if (loginState.signedIn === false) {
    content = <SignIn code={code} />
  } else {
    content = <LoadingRegion label={t("picker-opening")} />
  }
  return <main className={mainCss}>{content}</main>
}

/** The session ended while the picker was open. */
const SignIn: React.FC<{ code: string }> = ({ code }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <TitledCard title={t("link-sign-in-title")} lede={t("picker-sign-in-body")}>
      <div>
        <Link
          href={loginRoute(ltiDeepLinkRoute(code))}
          styledAsButton
          variant="primary"
          size="medium"
        >
          {t("link-sign-in-button")}
        </Link>
      </div>
    </TitledCard>
  )
}

const Picker: React.FC<{ code: string }> = ({ code }) => {
  const { t } = useTranslation(LTI_NS)
  const [opening, setOpening] = useState<LtiPickerOpening | null>(null)
  const [openError, setOpenError] = useState<unknown>(null)
  const [openCourse, setOpenCourse] = useState<OpenCourse | null>(null)
  const hasStarted = useRef(false)
  const relay = useRef<PickerRelay | null>(null)
  const headingRef = useRef<HTMLHeadingElement>(null)

  useEffect(() => {
    const connected = connectToRelay()
    relay.current = connected
    return () => connected.disconnect()
  }, [])

  // Once: opening a refused picker again would log the refusal again.
  useEffect(() => {
    if (hasStarted.current) {
      return
    }
    hasStarted.current = true
    openLtiPicker({ body: { code } }).then(setOpening, setOpenError)
  }, [code])

  const courseOpening = useToastMutation(
    (courseId: string) => openLtiPickerCourse({ body: { code, course_id: courseId } }),
    { notify: false },
    {
      onSuccess: (answer, courseId) => {
        if (answer.status === "opened") {
          setOpenCourse({ courseId, content: answer.content })
        }
      },
    },
  )

  const submission = useToastMutation(
    async ({ fromFrame, items }: Choice): Promise<SubmissionResult> => {
      if (fromFrame && !(await relay.current?.isReady())) {
        return { status: UNREACHABLE }
      }
      const answer = await submitLtiPicker({ body: { code, items } })
      if (answer.status === "refused") {
        return answer
      }
      if (!fromFrame) {
        submitHere(answer.code, answer.submit_path)
        return { status: LEAVING }
      }
      const result: HandOverResult = (await relay.current?.handOver(answer.code)) ?? LOST
      return { status: result }
    },
    { notify: false },
    {
      onSuccess: ({ status }) => {
        if (status === "sent") {
          window.close()
        }
      },
    },
  )

  const answer = submission.data
  const refusedCourse = courseOpening.data?.status === "refused" ? courseOpening.data : null
  // Each of these replaces the form that the teacher was in.
  const outcome = answer ?? submission.error ?? refusedCourse ?? courseOpening.error
  useEffect(() => {
    if (outcome && headingRef.current) {
      return focusProgrammatically(headingRef.current)
    }
    return undefined
  }, [outcome])

  if (openError) {
    return <ErrorNotice error={openError} headingLevel={1} />
  }
  const mayHavePublished = submission.variables?.items.some((item) => item.may_publish) ?? false
  const publishedNotice =
    mayHavePublished && opening?.status === "opened" ? (
      <p>
        {t("picker-maybe-published", {
          platform: opening.platform_name,
          section: t("launch-exam-publications-title"),
          action: t("launch-unpublish"),
        })}
      </p>
    ) : null
  if (submission.isError) {
    // The code may be spent, so the form is not offered again.
    return (
      <TitledCard
        title={t("picker-failed-title")}
        lede={t("picker-closed-body")}
        headingRef={headingRef}
        isWarning
      >
        {publishedNotice}
        <ErrorNotice error={submission.error} density="compact" />
      </TitledCard>
    )
  }
  if (courseOpening.isError) {
    return (
      <TitledCard
        title={t("picker-course-failed-title")}
        lede={t("picker-unreachable-body")}
        headingRef={headingRef}
        isWarning
      >
        <ErrorNotice error={courseOpening.error} density="compact" />
      </TitledCard>
    )
  }
  if (refusedCourse) {
    return <LaunchError refusal={refusedCourse} headingRef={headingRef} />
  }
  if (opening === null || answer?.status === "leaving") {
    return <LoadingRegion label={t("picker-opening")} />
  }
  if (opening.status === "refused") {
    return <LaunchError refusal={opening} />
  }
  switch (answer?.status) {
    case undefined:
      return (
        <TitledCard
          title={t("picker-title")}
          lede={t("picker-instructions", { platform: opening.platform_name })}
        >
          <PickerForm
            platformName={opening.platform_name}
            acceptsMultiple={opening.accepts_multiple}
            maxItems={opening.max_items}
            groups={opening.groups}
            courses={opening.courses}
            openCourse={openCourse}
            isOpeningCourse={courseOpening.isPending}
            isSubmitting={submission.isPending}
            onOpenCourse={(courseId) => courseOpening.mutate(courseId)}
            onPick={(items) => submission.mutate({ fromFrame: opening.from_frame, items })}
          />
        </TitledCard>
      )
    case "refused":
      return <LaunchError refusal={answer} headingRef={headingRef} />
    case "sent":
      return (
        <TitledCard
          title={t("picker-done-title")}
          lede={t("picker-done-body")}
          headingRef={headingRef}
        />
      )
    case "lost":
      return (
        <TitledCard
          title={t("picker-closed-title")}
          lede={t("picker-closed-body")}
          headingRef={headingRef}
          isWarning
        >
          {publishedNotice}
        </TitledCard>
      )
    case "unreachable":
      return (
        <TitledCard
          title={t("picker-closed-title")}
          lede={t("picker-unreachable-body")}
          headingRef={headingRef}
          isWarning
        />
      )
  }
}

export default withErrorBoundary(withLtiEnabled(LtiDeepLinkPage, RootNotFound))
