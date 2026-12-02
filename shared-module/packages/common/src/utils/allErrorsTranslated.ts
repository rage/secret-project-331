import type { MessageKey } from "../generated/errors-api/types.generated"
import type errors from "../locales/en/errors.json"

type Flatten2<Type> = Type extends string
  ? Type
  : Type extends Record<infer Key, infer _Value>
    ? Key
    : never

type AllMessageKeys = Exclude<Flatten2<MessageKey>, "database_constraint">

type TranslatedErrors = keyof (typeof errors)["error-message-key"]

/**
 * Checks that all error message keys in generated type `MessageKey` has web-frontend translations in
 * `@/shared-module/common/locales/en/errors.json` under `"error-message-key"`. For example, if value
 * `forbidden` does not have a translation, then `satisfies` below should show an error
 * "Type 'AllMessageKeys' does not satisfy the expected type...
 * Type '"forbidden"' is not assignable to type...".
 */
// @ts-expect-error: Intentional type check: any missing translation should give an error.
function _checkAllErrorsTranslated(keys: AllMessageKeys) {
  keys satisfies TranslatedErrors
}
