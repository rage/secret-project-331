import type { TFunction } from "i18next"

/**
 * A `t` of any namespace this service loads, for helpers that both a feature with its own namespace
 * and the rest of the app call. `TFunction` is invariant in its namespace, so one namespace's `t`
 * does not type-check as another's.
 */
export type ServiceTFunction = TFunction<"main-frontend" | "credit-registration" | "lti">
