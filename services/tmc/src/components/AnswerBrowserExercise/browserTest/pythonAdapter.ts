import type { BrowserTestRunnerAdapter } from "./types"

const toPythonStringLiteral = (text: string) => `"${btoa(unescape(encodeURIComponent(text)))}"`

/**
 * Builds the full script for the Python runtime: injects the base64-encoded user code and its
 * path, which the server-generated script reads as __webeditor_user_code_b64 and
 * __webeditor_user_code_path_b64.
 */
function buildScript(specScript: string, userCode: string, filepath: string): string {
  return [
    `__webeditor_user_code_b64 = ${toPythonStringLiteral(userCode)}`,
    `__webeditor_user_code_path_b64 = ${toPythonStringLiteral(filepath)}`,
    specScript,
  ].join("\n")
}

export function getPythonBrowserTestAdapter(): BrowserTestRunnerAdapter {
  return {
    canRun(filepath: string): boolean {
      return filepath.endsWith(".py")
    },
    buildScript,
  }
}
