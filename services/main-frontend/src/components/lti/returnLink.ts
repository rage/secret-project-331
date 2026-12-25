"use client"

import type { TFunction } from "i18next"
import { useAtom } from "jotai"
import { useContext, useEffect } from "react"
import { useTranslation } from "react-i18next"

import type { LtiReturnLink } from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import { LTI_NS } from "./constants"
import { expiringTabAtom } from "./expiringTabAtom"
import { useLtiEnabled } from "./useLtiEnabled"

const STORAGE_KEY = "lti-return-link"
/** Longer than an exam, for a tab that is left open. */
const LIFETIME_MS = 12 * 60 * 60 * 1000

type StoredReturnLink = LtiReturnLink & {
  /** Whether it has been used signed in, so that it ends with the logout. */
  is_signed_in: boolean
}

/** The way back to the platform this visit came from. Write what the server answered to a launch. */
export const ltiReturnLinkAtom = expiringTabAtom<StoredReturnLink>(STORAGE_KEY, LIFETIME_MS)

/**
 * `null` for a visit that did not come from a platform. Forgotten on logout: the address can hold a session
 * key of the platform.
 */
export function useLtiReturnLink(): { label: string; url: string } | null {
  const [link, setLink] = useAtom(ltiReturnLinkAtom)
  const { signedIn } = useContext(LoginStateContext)
  const { isEnabled } = useLtiEnabled({ isNeeded: link !== null })
  const isLoggedOut = link?.is_signed_in === true && signedIn === false
  useEffect(() => {
    if (isLoggedOut) {
      setLink(null)
    } else if (link && !link.is_signed_in && signedIn === true) {
      setLink({ ...link, is_signed_in: true })
    }
  }, [isLoggedOut, link, setLink, signedIn])

  const isShown = isEnabled && link !== null && typeof signedIn === "boolean" && !isLoggedOut
  const { t, ready } = useTranslation(isShown ? LTI_NS : "main-frontend")
  if (!isShown || ready === false) {
    return null
  }
  const tLti = t as TFunction<typeof LTI_NS>
  return {
    label: tLti("signup-back-to-platform", { platform: link.platform_name }),
    url: link.url,
  }
}
