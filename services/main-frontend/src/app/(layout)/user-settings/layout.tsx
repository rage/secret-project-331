"use client"

import { css, cx } from "@emotion/css"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import {
  type RouteTabDefinition,
  RouteTabList,
} from "@/components/Navigation/RouteTabList/RouteTabList"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import {
  userSettingsPermissionsRoute,
  userSettingsRoute,
  userSettingsStudentNumberRoute,
} from "@/shared-module/common/utils/routes"
import { pageTitleCss } from "@/shared-module/components"

const KEY_ACCOUNT = "account"
const KEY_STUDENT_NUMBER = "student-number"
const KEY_PERMISSIONS = "permissions"

const UserSettingsLayout: React.FC<React.PropsWithChildren> = ({ children }) => {
  const { t } = useTranslation()
  // Low baseline order: nested pages (account, permissions) register a higher order and win, and
  // this only shows for the section's redirect stub. Mirrors the course-material layout pattern.
  usePageTitle(t("user-settings"), { order: 0 })

  const tabs = useMemo(
    (): RouteTabDefinition[] => [
      { key: KEY_ACCOUNT, title: t("user-settings-account-tab"), href: userSettingsRoute() },
      {
        key: KEY_STUDENT_NUMBER,
        title: t("user-settings-student-number-tab"),
        href: userSettingsStudentNumberRoute(),
      },
      {
        key: KEY_PERMISSIONS,
        title: t("user-settings-permissions-tab"),
        href: userSettingsPermissionsRoute(),
      },
    ],
    [t],
  )

  return (
    <div
      className={css`
        max-width: 800px;
        margin: 0 auto;
        padding: 1.5rem 1rem;
        ${respondToOrLarger.md} {
          padding: 2.5rem 1.5rem;
        }
      `}
    >
      <h1
        className={cx(
          pageTitleCss,
          css`
            margin-bottom: 1.75rem;
            ${respondToOrLarger.md} {
              margin-bottom: 2rem;
            }
          `,
        )}
      >
        {t("user-settings")}
      </h1>

      <RouteTabList aria-label={t("user-settings")} tabs={tabs} shouldWrapOnPhone />
      {children}
    </div>
  )
}

export default withSignedIn(UserSettingsLayout)
