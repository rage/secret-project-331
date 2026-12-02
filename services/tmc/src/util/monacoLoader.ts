import { loader } from "@monaco-editor/react"

import basePath from "@/lib/basePath"

// Unconfigured, @monaco-editor/react fetches Monaco from cdn.jsdelivr.net. Absolute, because the
// sandboxed iframe's opaque origin cannot resolve a relative URL.
if (typeof window !== "undefined") {
  loader.config({
    paths: { vs: new URL(`${basePath()}/monaco-editor/min/vs`, window.location.href).href },
  })
}
