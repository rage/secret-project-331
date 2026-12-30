import type { RegistrationSisuFinding } from "@/generated/api/types.generated"

/** How a problem bears on one registration. */
export type ProblemRelation = "causes" | "affects" | "does_not_affect"

/** A finding that accounts for where the registration is stuck causes it; else it may affect it. */
export const relationOf = (finding: RegistrationSisuFinding): ProblemRelation => {
  if (finding.holds_up_registration) {
    return "causes"
  }
  return finding.affects_student ? "affects" : "does_not_affect"
}
