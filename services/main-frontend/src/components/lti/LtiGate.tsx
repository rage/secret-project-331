"use client"

import type { ComponentType } from "react"
import React from "react"

import NotFoundContent from "@/app/(layout)/NotFoundContent"
import { useEverTrue } from "@/shared-module/common/hooks/useEverTrue"
import { LoadingRegion } from "@/shared-module/components"

import { useLtiEnabled } from "./useLtiEnabled"

/** Renders its children only while LTI is on, so that they load no strings or data otherwise. */
export const IfLtiEnabled: React.FC<React.PropsWithChildren> = ({ children }) =>
  useLtiEnabled().isEnabled ? children : null

/** Makes a page or layout answer as an unknown address while LTI is off. */
export function withLtiEnabled<T extends object>(
  Component: ComponentType<T>,
  NotFound: ComponentType = NotFoundContent,
): React.FC<T> {
  // oxlint-disable-next-line unicorn/consistent-function-scoping -- captures Component from HOC scope
  const LtiPage: React.FC<T> = (props) => {
    const { isEnabled, isLoading } = useLtiEnabled()
    // A logout empties the query cache, which must not remount a page that is in use.
    const isShown = useEverTrue(isEnabled)
    if (isShown) {
      return <Component {...props} />
    }
    return isLoading ? <LoadingRegion /> : <NotFound />
  }
  return LtiPage
}
