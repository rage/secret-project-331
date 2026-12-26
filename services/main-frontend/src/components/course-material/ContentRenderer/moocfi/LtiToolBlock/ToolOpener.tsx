"use client"

import React, { useContext, useState } from "react"
import { useTranslation } from "react-i18next"

import { LTI_NS } from "@/components/lti/constants"
import type { LtiToolOnPage } from "@/generated/api/types.generated"
import ToolFrame from "@/shared-module/common/components/lti/ToolFrame"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { Button, Link } from "@/shared-module/components"

interface ToolOpenerProps {
  tool: LtiToolOnPage
  /** Where a signed-out user logs in. Without it there is no link, for a place that has its own. */
  loginHref?: string
}

/** The tool's opener, and a link to what the tool receives. */
const ToolOpener: React.FC<ToolOpenerProps> = ({ tool, loginHref }) => {
  const { t } = useTranslation(LTI_NS)
  return (
    <>
      <Opener tool={tool} {...(loginHref !== undefined && { loginHref })} />
      {tool.notice_url && (
        <p>
          <Link href={tool.notice_url} target="_blank" rel="noopener">
            {t("tool-block-notice")}
          </Link>
        </p>
      )}
    </>
  )
}

/** Opens a tool in a frame or a new window. Nothing is sent to the tool before the user opens it. */
const Opener: React.FC<ToolOpenerProps> = ({ tool, loginHref }) => {
  const { t } = useTranslation(LTI_NS)
  const { signedIn } = useContext(LoginStateContext)
  const [isOpen, setIsOpen] = useState(false)

  if (!tool.launch_url) {
    switch (tool.unavailable_reason) {
      case "not_in_course":
        return <p>{t("tool-block-not-in-course")}</p>
      case "chapter_not_unlocked":
        return <p>{t("tool-block-chapter-not-unlocked")}</p>
      default:
        return <p>{t("tool-block-unavailable")}</p>
    }
  }
  if (!signedIn) {
    return (
      <>
        <p>{t("tool-block-sign-in")}</p>
        {loginHref && (
          <Link href={loginHref} styledAsButton variant="primary" size="medium">
            {t("link-sign-in-button")}
          </Link>
        )}
      </>
    )
  }
  if (isOpen) {
    return (
      <ToolFrame
        url={tool.launch_url}
        title={tool.title}
        origins={tool.tool_origins}
        allowMediaCapture={tool.allow_media_capture}
      />
    )
  }
  return tool.opens_in_new_window ? (
    <Link
      href={tool.launch_url}
      target="_blank"
      rel="noopener"
      styledAsButton
      variant="primary"
      size="medium"
    >
      {t("tool-block-open", { title: tool.title })}
    </Link>
  ) : (
    <Button variant="primary" size="medium" onClick={() => setIsOpen(true)}>
      {t("tool-block-open", { title: tool.title })}
    </Button>
  )
}

export default ToolOpener
