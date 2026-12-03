import type { Query } from "@tanstack/react-query"

/** `_id` of a generated query key, e.g. "getLanguageVersionReport". */
export function generatedQueryId(query: Query): unknown {
  const [key] = query.queryKey
  return typeof key === "object" && key !== null && "_id" in key ? key._id : undefined
}
