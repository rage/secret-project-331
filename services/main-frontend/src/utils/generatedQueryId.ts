import type { Query, QueryKey } from "@tanstack/react-query"

/** `_id` of a generated query key, e.g. "getLanguageVersionReport", from the query or its key. */
export function generatedQueryId(query: Query | QueryKey): unknown {
  const [key] = "queryKey" in query ? query.queryKey : query
  return typeof key === "object" && key !== null && "_id" in key ? key._id : undefined
}
