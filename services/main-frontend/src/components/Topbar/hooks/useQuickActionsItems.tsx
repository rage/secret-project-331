"use client"

import { useAtomValue } from "jotai"
import type { ReactElement } from "react"
import { useContext, useMemo } from "react"
import { useTranslation } from "react-i18next"

import { useLtiReturnLink } from "@/components/lti/returnLink"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"
import { includeIf, omitUndefined } from "@/shared-module/common/utils/nullability"
import { editPageRoute, manageCourseRoute } from "@/shared-module/common/utils/routes"
import { currentCourseIdAtom, currentPageIdAtom } from "@/state/course-material/selectors"

import type { DropdownMenuItem } from "../../DropdownMenu"

export interface UseQuickActionsItemsProps {
  menuOptions?:
    | {
        type: "link" | "action" | "separator"
        label?: string
        href?: string
        onAction?: () => void
        icon?: ReactElement
        isDestructive?: boolean
      }[]
    | undefined
  courseId?: string | null | undefined
  onMenuClose?: () => void
  onCourseSettingsOpen?: () => void
}

export interface UseQuickActionsItemsResult {
  items: DropdownMenuItem[]
  shouldShow: boolean
}

export function useQuickActionsItems({
  menuOptions,
  courseId,
  onMenuClose,
  onCourseSettingsOpen,
}: UseQuickActionsItemsProps = {}): UseQuickActionsItemsResult {
  const { t } = useTranslation()
  const loginStateContext = useContext(LoginStateContext)

  const courseIdFromState = useAtomValue(currentCourseIdAtom)
  const effectiveCourseId = courseId ?? courseIdFromState ?? null
  const currentPageId = useAtomValue(currentPageIdAtom)
  const returnLink = useLtiReturnLink()
  const returnLabel = returnLink?.label
  const returnUrl = returnLink?.url

  const permissionCheck = useAuthorizeMultiple(
    effectiveCourseId
      ? [
          {
            action: { type: "teach" },
            resource: { type: "course", id: effectiveCourseId },
          },
        ]
      : [],
  )

  const hasPermission =
    effectiveCourseId &&
    permissionCheck.isSuccess &&
    permissionCheck.data &&
    permissionCheck.data[0] === true

  const hasCustomOptions = menuOptions && menuOptions.some((item) => item.type !== "separator")

  const quickActions = useMemo(() => {
    if (menuOptions) {
      return menuOptions
    }

    const items: Omit<DropdownMenuItem, "id">[] = []

    if (returnLabel && returnUrl) {
      items.push({ type: "link", label: returnLabel, href: returnUrl })
    }

    const isSignedIn = loginStateContext.signedIn === true
    const shouldShowCourseSettings = isSignedIn && effectiveCourseId !== null

    if (shouldShowCourseSettings || hasPermission) {
      if (items.length > 0) {
        items.push({ type: "separator" })
      }
      if (shouldShowCourseSettings) {
        items.push({
          type: "action",
          label: t("course-settings"),
          onAction: () => {
            onCourseSettingsOpen?.()
            onMenuClose?.()
          },
        })
      }

      if (hasPermission && effectiveCourseId) {
        if (shouldShowCourseSettings) {
          items.push({
            type: "separator",
          })
        }
        if (currentPageId) {
          items.push({
            type: "link",
            label: t("button-text-edit-page"),
            href: editPageRoute(currentPageId),
          })
        }
        items.push({
          type: "link",
          label: t("button-text-manage-course"),
          href: manageCourseRoute(effectiveCourseId),
        })
      }
    }

    return items
  }, [
    menuOptions,
    effectiveCourseId,
    hasPermission,
    loginStateContext.signedIn,
    currentPageId,
    returnLabel,
    returnUrl,
    t,
    onMenuClose,
    onCourseSettingsOpen,
  ])

  const hasVisibleOptions = useMemo(() => {
    if (hasCustomOptions) {
      return true
    }
    return quickActions.some((item) => item.type !== "separator")
  }, [hasCustomOptions, quickActions])

  const items: DropdownMenuItem[] = useMemo(() => {
    return quickActions.map((item, idx) => {
      if (item.type === "separator") {
        return {
          // oxlint-disable-next-line i18next/no-literal-string
          id: `quick-sep-${idx}`,
          type: "separator" as const,
        }
      }

      return {
        // oxlint-disable-next-line i18next/no-literal-string
        id: `quick-${item.href || item.label || idx}`,
        type: item.type,
        ...omitUndefined({ label: item.label, href: item.href }),
        ...includeIf(item.onAction, {
          onAction: () => {
            item.onAction?.()
            onMenuClose?.()
          },
        }),
        ...omitUndefined({ icon: item.icon, isDestructive: item.isDestructive }),
      }
    })
  }, [quickActions, onMenuClose])

  return {
    items,
    shouldShow: hasVisibleOptions,
  }
}
