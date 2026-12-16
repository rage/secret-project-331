import type {
  CheckSpec,
  SisuCatalogCheck,
  SisuCodeSetup,
  SisuFindingView,
} from "@/generated/api/types.generated"

import { type SisuSetupState, sisuSetupState } from "./sisuCopy"

/** Where one check stands on a code: a confirmed finding, an informational one, or nothing found. */
export type CheckStatus = "problem" | "note" | "passed"

/** The `ChecksTable` filter chips. `open` is problems and notes. */
export type ChecksFilter = "open" | CheckStatus | "all"

export const CHECK_STATUS_ORDER: readonly CheckStatus[] = ["problem", "note", "passed"]

/** A check with an open finding is a problem or a note by its tier; otherwise it passed. */
export const checkStatusOf = (spec: CheckSpec, hasOpenFinding: boolean): CheckStatus => {
  if (!hasOpenFinding) {
    return "passed"
  }
  return spec.tier === "confirmed" ? "problem" : "note"
}

/** A code's open findings per check, the earliest first, so a check's row can show its first. */
export const findingsByCheck = (
  findings: readonly SisuFindingView[],
): Map<SisuCatalogCheck, SisuFindingView[]> => {
  const byCheck = new Map<SisuCatalogCheck, SisuFindingView[]>()
  for (const finding of findings.toSorted((a, b) =>
    a.first_seen_at.localeCompare(b.first_seen_at),
  )) {
    byCheck.set(finding.check_id, [...(byCheck.get(finding.check_id) ?? []), finding])
  }
  return byCheck
}

/** Confirmed findings only: the ones that count as problems. */
export const confirmedProblemCount = (findings: readonly SisuFindingView[]): number =>
  new Set(findings.filter((f) => f.spec.tier === "confirmed").map((f) => f.check_id)).size

/** The filter a `ChecksTable` opens on: problems and notes, with passed checks folded away. */
export const DEFAULT_FILTER: ChecksFilter = "open"

export const SHOW_ALL_FILTER: ChecksFilter = "all"

/** The filter chips in order. */
export const ALL_FILTERS: readonly ChecksFilter[] = ["open", "problem", "note", "passed", "all"]

/** A code's setup state from its last check and its open confirmed problems. */
export const codeSetupState = (setup: SisuCodeSetup): SisuSetupState =>
  sisuSetupState(setup.check?.last_outcome, confirmedProblemCount(setup.findings))
