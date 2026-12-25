import { isRecord } from "@/shared-module/common/utils/objects"

/** The message of the page that `deep-link/return` answers with. */
const CONTENT_MESSAGE = "lti-deep-linking-content"

export interface ReturnedContent {
  /** The links that were created or changed, in the tool's order. */
  linkIds: string[]
  /** The tool's own words to the teacher. */
  message: string | null
}

/** The content in a message of the picker's frame, or `null` for other messages. */
export function parseReturnedContent(message: unknown): ReturnedContent | null {
  if (!isRecord(message) || message.type !== CONTENT_MESSAGE || !isRecord(message.content)) {
    return null
  }
  const { link_ids: linkIds, message: text } = message.content
  if (!Array.isArray(linkIds) || !linkIds.every((id) => typeof id === "string")) {
    return null
  }
  return { linkIds, message: typeof text === "string" ? text : null }
}

/** The picker's address for what the editor can take. */
export function contentPickerUrl(
  url: string,
  placement: string,
  acceptMultiple: boolean,
  linkId?: string,
): string {
  const picker = new URL(url)
  picker.searchParams.set("placement", placement)
  picker.searchParams.set("accept_multiple", String(acceptMultiple))
  if (linkId) {
    picker.searchParams.set("link_id", linkId)
  }
  return picker.toString()
}
