import { useState } from "react"

import { isAppApiError } from "@/shared-module/common/errors/AppApiError"

const HTTP_CONFLICT = 409

/** Tracks a change refused because the registration was no longer the one shown. */
export default function useStaleRegistration(refetch: () => unknown) {
  const [isStale, setIsStale] = useState(false)

  return {
    isStale,
    options: {
      onMutate: () => setIsStale(false),
      onError: async (error: unknown) => {
        if (isAppApiError(error) && error.status === HTTP_CONFLICT) {
          setIsStale(true)
          await refetch()
        }
      },
    },
  }
}
