"use client"

import { useQuery } from "@tanstack/react-query"

import { getLtiStatusOptions } from "@/generated/api/@tanstack/react-query.generated"

/**
 * Whether the server has LTI on. Counts as off while loading and if the server does not answer.
 * With `isNeeded` false, nothing is asked.
 */
export function useLtiEnabled({ isNeeded = true }: { isNeeded?: boolean } = {}) {
  const { data, isLoading } = useQuery({
    ...getLtiStatusOptions(),
    enabled: isNeeded,
    // Changes only when the server restarts.
    staleTime: Infinity,
    gcTime: Infinity,
  })
  return { isEnabled: data?.enabled === true, isLoading }
}
