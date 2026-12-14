const fs = require("fs")
const Module = require("module")

/*
 * nwsapi caches only 1000 compiled selectors, and importing `@/shared-module/components` injects
 * about that many rules. Past the limit every getComputedStyle recompiles them all, so dialog and
 * date picker tests run ~5x slower and time out. The limit is a constant in nwsapi's source, so it
 * is raised there before jsdom loads it.
 */
const SELECTOR_CACHE_LIMIT = "CACHE_LIMIT = 1000,"
const RAISED_SELECTOR_CACHE_LIMIT = "CACHE_LIMIT = 100000,"

const jsdomPath = require.resolve("jsdom", { paths: [require.resolve("jest-environment-jsdom")] })
const nwsapiPath = require.resolve("nwsapi", { paths: [jsdomPath] })
const source = fs.readFileSync(nwsapiPath, "utf8")
if (!source.includes(SELECTOR_CACHE_LIMIT)) {
  throw new Error(
    "nwsapi no longer declares its selector cache limit the way tests/jsdom-environment.js expects. Check whether the limit still exists and update or remove the override.",
  )
}
const nwsapiModule = new Module(nwsapiPath, module)
nwsapiModule.filename = nwsapiPath
nwsapiModule.paths = Module._nodeModulePaths(require("path").dirname(nwsapiPath))
nwsapiModule._compile(source.replace(SELECTOR_CACHE_LIMIT, RAISED_SELECTOR_CACHE_LIMIT), nwsapiPath)
nwsapiModule.loaded = true
require.cache[nwsapiPath] = nwsapiModule

module.exports = require("jest-environment-jsdom")
