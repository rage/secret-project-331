import { css } from "@emotion/css"

import type { QueryParamFilters } from "@/components/credit-registration/admin/useQueryParamFilters"

export const filterFormCss = css`
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
  gap: var(--space-3);
  align-items: start;
`

/** A local date-time from a field as the instant the API takes. */
export const toUtc = (local: string | undefined): string | undefined => {
  const date = local ? new Date(local) : undefined
  return date && !Number.isNaN(date.getTime()) ? date.toISOString() : undefined
}

/** Seeds the submit-applied text fields from the URL. */
export const textFilterFields =
  <Name extends string>(names: readonly Name[]) =>
  ({ param }: QueryParamFilters) =>
    Object.fromEntries(names.map((name) => [name, param(name) ?? ""])) as Record<Name, string>
