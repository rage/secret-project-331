import type { MyCreditRegistrationNotice } from "@/generated/api/types.generated"
import { primaryLanguage } from "@/shared-module/common/utils/language"

const FALLBACK_LANGUAGE = "en"

/**
 * The notice's text in `language` (an i18next language such as "fi" or "en-US"), else in its
 * primary language, else English, else whichever it has.
 */
export const noticeContentFor = (notice: MyCreditRegistrationNotice, language: string): string => {
  const byLanguage = new Map(
    notice.translations.map((translation) => [translation.language_code, translation.content]),
  )
  return (
    [language, primaryLanguage(language), FALLBACK_LANGUAGE]
      .map((candidate) => byLanguage.get(candidate))
      .find((content) => content !== undefined) ??
    notice.translations[0]?.content ??
    ""
  )
}
