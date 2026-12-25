/** Custom parameters of an LTI tool as text, one `name=value` per line. */
export function formatCustomParameters(parameters: Record<string, string>): string {
  return Object.entries(parameters)
    .map(([name, value]) => `${name}=${value}`)
    .join("\n")
}

/** `null` if a line is not `name=value` or repeats a name. Values are kept exactly as written. */
export function parseCustomParameters(text: string): Record<string, string> | null {
  const parameters = new Map<string, string>()
  for (const line of text.split("\n").filter((candidate) => candidate.trim() !== "")) {
    const separator = line.indexOf("=")
    const name = line.slice(0, Math.max(separator, 0)).trim()
    if (name === "" || parameters.has(name)) {
      return null
    }
    parameters.set(name, line.slice(separator + 1))
  }
  return Object.fromEntries(parameters)
}
