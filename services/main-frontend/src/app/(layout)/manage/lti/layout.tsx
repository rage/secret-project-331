"use client"

import { useQuery } from "@tanstack/react-query"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import { useRegisterBreadcrumbs } from "@/components/breadcrumbs/useRegisterBreadcrumbs"
import { LTI_NS } from "@/components/lti/constants"
import { withLtiEnabled } from "@/components/lti/LtiGate"
import type { RouteTabDefinition } from "@/components/Navigation/RouteTabList/RouteTab"
import { RouteTabList } from "@/components/Navigation/RouteTabList/RouteTabList"
import { RouteTabPageTitle } from "@/components/Navigation/RouteTabList/RouteTabPageTitle"
import { getLtiAdminSettingsOptions } from "@/generated/api/@tanstack/react-query.generated"
import { withSignedIn } from "@/shared-module/common/contexts/LoginStateContext"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"
import {
  manageLtiLaunchesRoute,
  manageLtiPlatformsRoute,
  manageLtiRoute,
  manageLtiToolsRoute,
  manageLtiUserLinksRoute,
} from "@/shared-module/common/utils/ltiRoutes"
import withErrorBoundary from "@/shared-module/common/utils/withErrorBoundary"
import { ErrorNotice, LoadingRegion } from "@/shared-module/components"

const KEY_PLATFORMS = "platforms"
const KEY_TOOLS = "tools"
const KEY_LAUNCHES = "launches"
const KEY_USER_LINKS = "user-links"

const LtiSection: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useTranslation(LTI_NS)
  const settings = useQuery(getLtiAdminSettingsOptions())
  const toolsEnabled = settings.data?.tools_enabled ?? false

  const crumbs = useMemo(
    () => [{ isLoading: false as const, label: t("nav-title"), href: manageLtiRoute() }],
    [t],
  )
  useRegisterBreadcrumbs({ key: "lti", order: 10, crumbs })

  const tabs = useMemo(
    (): RouteTabDefinition[] => [
      {
        key: KEY_PLATFORMS,
        title: t("nav-tab-platforms"),
        href: manageLtiPlatformsRoute(),
        pathPrefix: manageLtiPlatformsRoute(),
      },
      ...(toolsEnabled
        ? [
            {
              key: KEY_TOOLS,
              title: t("nav-tab-tools"),
              href: manageLtiToolsRoute(),
              pathPrefix: manageLtiToolsRoute(),
            },
          ]
        : []),
      {
        key: KEY_LAUNCHES,
        title: t("nav-tab-launches"),
        href: manageLtiLaunchesRoute(),
        pathPrefix: manageLtiLaunchesRoute(),
      },
      {
        key: KEY_USER_LINKS,
        title: t("user-links-admin-tab"),
        href: manageLtiUserLinksRoute(),
        pathPrefix: manageLtiUserLinksRoute(),
      },
    ],
    [t, toolsEnabled],
  )

  return (
    <>
      <RouteTabPageTitle tabs={tabs} entityName={t("nav-title")} order={20} />
      <RouteTabList tabs={tabs} />
      {children}
    </>
  )
}

/** For global admins only, as are the endpoints behind it. */
const ManageLtiLayout: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useTranslation(LTI_NS)
  const permission = useAuthorizeMultiple([
    { action: { type: "administrate" }, resource: { type: "global_permissions" } },
  ])

  if (permission.isPending) {
    return <LoadingRegion />
  }
  if (permission.data?.[0] !== true) {
    return <ErrorNotice error={t("error-unauthorized")} />
  }
  return <LtiSection>{children}</LtiSection>
}

export default withErrorBoundary(withLtiEnabled(withSignedIn(ManageLtiLayout)))
