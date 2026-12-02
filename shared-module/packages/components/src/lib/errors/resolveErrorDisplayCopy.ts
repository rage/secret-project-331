import type { TFunction } from "i18next"

import type { ErrorViewModel } from "./normalizeErrorForDisplay"

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null
}

export interface ResolvedErrorDisplayCopy {
  title: string
  message: string | null
}

function resolveIssueCodeMessage(error: ErrorViewModel, t: TFunction<"errors">): string | null {
  const firstIssueCode = error.issues.find((issue) => typeof issue.code === "string")?.code
  if (!firstIssueCode) {
    return null
  }
  const localized = t(`error-issue-code.${firstIssueCode}.message`, { defaultValue: "" })
  return localized.trim() === "" ? null : localized
}

/** Renders the lists in a chapter unlock refusal's metadata as text the message can interpolate. */
function formatMetadataLists(
  metadata: Record<string, unknown>,
  t: TFunction<"errors">,
): Record<string, string> {
  const lists: Record<string, string> = {}
  if (Array.isArray(metadata.exercises)) {
    lists.exercises = metadata.exercises
      .filter(isRecord)
      .map((exercise) =>
        t("error-metadata.exercise-in-chapter", {
          name: exercise.exercise_name,
          chapterNumber: exercise.chapter_number,
          chapterName: exercise.chapter_name,
        }),
      )
      .join(", ")
  }
  if (Array.isArray(metadata.module_names)) {
    lists.modules = metadata.module_names
      .map((name) =>
        typeof name === "string"
          ? t("error-metadata.named-module", { name })
          : t("error-metadata.default-module"),
      )
      .join(", ")
  }
  return lists
}

/**
 * Resolves localized user-facing title and message from normalized error data.
 */
export function resolveErrorDisplayCopy(
  error: ErrorViewModel,
  t: TFunction<"errors">,
): ResolvedErrorDisplayCopy {
  const localizedTitle = error.messageKey
    ? t(`error-message-key.${error.messageKey}.title`, { defaultValue: error.title })
    : error.title

  const issueCodeMessage = resolveIssueCodeMessage(error, t)
  if (issueCodeMessage) {
    return {
      title: localizedTitle,
      message: issueCodeMessage,
    }
  }

  const translationVariables = isRecord(error.metadata)
    ? { ...error.metadata, ...formatMetadataLists(error.metadata, t) }
    : null

  if (error.messageKey) {
    const localizedMessage = t(`error-message-key.${error.messageKey}.message`, {
      defaultValue: "",
      ...translationVariables,
    })
    if (localizedMessage.trim() !== "") {
      return {
        title: localizedTitle,
        message: localizedMessage,
      }
    }
  }

  return {
    title: localizedTitle,
    message: error.message,
  }
}
