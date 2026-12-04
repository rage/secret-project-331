import { useEffect, useState } from "react"

/** setTimeout fires at once for delays above this, so a longer wait is taken in steps. */
const MAX_TIMEOUT_MS = 2 ** 31 - 1

/** Whether now is still before `at`; turns false when `at` passes, without a refetch. */
export const useIsBefore = (at: string | null | undefined): boolean => {
  const atMs = at ? new Date(at).getTime() : null
  const [isBefore, setIsBefore] = useState(() => atMs !== null && Date.now() < atMs)

  useEffect(() => {
    if (atMs === null) {
      setIsBefore(false)
      return
    }
    let timeout: ReturnType<typeof setTimeout> | undefined
    const check = () => {
      const remainingMs = atMs - Date.now()
      setIsBefore(remainingMs > 0)
      if (remainingMs > 0) {
        timeout = setTimeout(check, Math.min(remainingMs, MAX_TIMEOUT_MS))
      }
    }
    check()
    return () => clearTimeout(timeout)
  }, [atMs])

  return isBefore
}
