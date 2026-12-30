import { useQuery } from "@tanstack/react-query"

import { adminPreviewLikelyIgnoringBatch } from "@/generated/api/sdk.generated"

/**
 * What the batch tool would do with the waiting students, at every level. Reads every course code's
 * enrollment list from Sisu, so a result is kept only while the dialog is open.
 */
export const useLikelyIgnoringBatchPreview = (isOpen: boolean) =>
  useQuery({
    // Closing switches the key, and `gcTime: 0` then drops the open one's result.
    queryKey: ["credit-registration-likely-ignoring-batch-preview", isOpen],
    queryFn: () => adminPreviewLikelyIgnoringBatch(),
    enabled: isOpen,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    refetchOnWindowFocus: false,
    retry: false,
  })
