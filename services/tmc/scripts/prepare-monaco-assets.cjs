/**
 * Copies Monaco's AMD build from the installed npm package to `public/monaco-editor/min/`, so the
 * editor loads from this service instead of @monaco-editor/react's default CDN.
 */
const fs = require("fs")
const path = require("path")

const root = path.resolve(__dirname, "..")
const source = path.join(root, "node_modules", "monaco-editor", "min")
const target = path.join(root, "public", "monaco-editor", "min")

fs.rmSync(path.dirname(target), { recursive: true, force: true })
fs.mkdirSync(path.dirname(target), { recursive: true })
fs.cpSync(source, target, { recursive: true })

console.log(`Copied Monaco assets to ${target}.`)
