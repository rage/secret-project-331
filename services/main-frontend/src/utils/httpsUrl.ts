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
 * `url` parsed when it is an absolute `https:` URL on one of `domains` or their subdomains,
 * otherwise null. For embeds that may load only from a known provider.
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
    return parsed.protocol === "https:" && isOnDomain ? parsed : null
  } catch {
    return null
  }
}
