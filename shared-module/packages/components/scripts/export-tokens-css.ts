import { writeFileSync } from "node:fs"

/**
 * Writes the design tokens as a plain `:root` stylesheet, for static HTML that cannot run emotion.
 * Usage (from `shared-module`): `pnpm run export-tokens-css <output file>`.
 */
import { cache } from "@emotion/css"

import "../src/styles/tokens"

const outputPath = process.argv[2]
if (!outputPath) {
  throw new Error("Usage: export-tokens-css <output file>")
}

// Without a document, emotion keeps each injected rule as a string instead of a style tag.
const rootRule = Object.values(cache.inserted).find(
  (rule): rule is string => typeof rule === "string" && rule.startsWith(":root{"),
)
if (!rootRule) {
  throw new Error("tokens.ts injected no :root rule")
}

const declarations = rootRule
  .slice(":root{".length, rootRule.lastIndexOf("}"))
  .split(/;(?=--)/)
  .map((declaration) => `  ${declaration.replace(/;$/, "")};`)

writeFileSync(
  outputPath,
  `/* Generated from shared-module/packages/components/src/styles/tokens.ts. Do not edit. */\n:root {\n${declarations.join("\n")}\n}\n`,
)
