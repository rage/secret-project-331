/**
 * `url` when it is an absolute `https:` URL, otherwise null. For links teachers type in, so one
 * such as `javascript:` never reaches an `href` or a redirect.
 */
export const httpsUrlOrNull = (url: string | null | undefined): string | null => {
  if (!url) {
    return null
  }
  try {
    return new URL(url).protocol === "https:" ? url : null
  } catch {
    return null
  }
}

/**
 * `url` parsed and upgraded to `https:` when it is an `http:` or `https:` URL on one of `domains`
 * or their subdomains, otherwise null. For embeds that may load only from a known provider; http
 * is accepted because older saved links use it.
 */
export const httpsUrlOnDomainsOrNull = (
  url: string | null | undefined,
  domains: readonly string[],
): URL | null => {
  if (!url) {
    return null
  }
  try {
    const parsed = new URL(url)
    const isOnDomain = domains.some(
      (domain) => parsed.hostname === domain || parsed.hostname.endsWith(`.${domain}`),
    )
    if (!isOnDomain || (parsed.protocol !== "https:" && parsed.protocol !== "http:")) {
      return null
    }
    parsed.protocol = "https:"
    return parsed
  } catch {
    return null
  }
}
