import type { MessageKey } from "../generated/errors-api/types.generated"
import type errors from "../locales/en/errors.json"

type Flatten2<Type> = Type extends string
  ? Type
  : Type extends Record<infer Key, infer _Value>
    ? Key
    : never

type AllMessageKeys = Exclude<Flatten2<MessageKey>, "database_constraint">

type TranslatedErrors = keyof (typeof errors)["error-message-key"]

function checkAllErrorsTranslated(keys?: AllMessageKeys) {
  if (!keys) {
    return
  }
  keys satisfies TranslatedErrors
}

checkAllErrorsTranslated()
