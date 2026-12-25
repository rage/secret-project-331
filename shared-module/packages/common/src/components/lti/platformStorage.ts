/** The LTI client-side postMessage storage: lets a tool in a frame do without third-party cookies. */

const CAPABILITIES = "lti.capabilities"
const PUT_DATA = "lti.put_data"
const GET_DATA = "lti.get_data"
const SUBJECTS = [CAPABILITIES, PUT_DATA, GET_DATA]

// The specification asks for at least this much per tool.
export const MAX_KEYS = 500
export const MAX_BYTES = 4096

const byteLength = (text: string): number => new TextEncoder().encode(text).length

type Answer = Record<string, unknown>

const failure = (code: string, message: string): Answer => ({ error: { code, message } })

/** Keeps data for as long as the returned function lives, apart for each origin. */
export function createPlatformStorage() {
  const dataByOrigin = new Map<string, Map<string, string>>()

  const answerTo = (origin: string, message: Record<string, unknown>): Answer => {
    const { subject, key, value } = message
    if (subject === CAPABILITIES) {
      return { supported_messages: SUBJECTS.map((supported) => ({ subject: supported })) }
    }
    if (typeof key !== "string" || key === "" || byteLength(key) > MAX_BYTES) {
      return failure("bad_request", "key is not a string of an accepted length")
    }
    const data = dataByOrigin.get(origin) ?? new Map<string, string>()
    dataByOrigin.set(origin, data)
    if (subject === GET_DATA) {
      const stored = data.get(key)
      return stored === undefined
        ? failure("key_not_found", "there is no data under the key")
        : { key, value: stored }
    }
    if (value === null || value === undefined || value === "") {
      data.delete(key)
      return { key, value: null }
    }
    if (typeof value !== "string") {
      return failure("bad_request", "value is not a string")
    }
    if (byteLength(value) > MAX_BYTES || (!data.has(key) && data.size >= MAX_KEYS)) {
      return failure("storage_exhaustion", "the value is too long or there are too many keys")
    }
    data.set(key, value)
    return { key, value }
  }

  /** The reply to a message, or `null` for messages that are not about the storage. */
  return (origin: string, message: unknown): Answer | null => {
    if (typeof message !== "object" || message === null) {
      return null
    }
    const { subject, message_id: messageId } = message as Record<string, unknown>
    if (typeof subject !== "string" || !SUBJECTS.includes(subject)) {
      return null
    }
    return {
      subject: `${subject}.response`,
      message_id: messageId,
      ...answerTo(origin, message as Record<string, unknown>),
    }
  }
}
