/**
 * The picker window's side of the relay in the platform's frame, which posts the choice on to the
 * platform. Must match the backend's `deep_link_relay.js`.
 */

const HELLO = "lti-picker-hello"
const WELCOME = "lti-picker-welcome"
const DONE = "lti-picker-done"
const RECEIVED = "lti-picker-received"

const ANSWER_TIMEOUT_MS = 5000

/** `sent` if the relay took the choice, `lost` if it did not answer. */
export type HandOverResult = "sent" | "lost"

export interface PickerRelay {
  /** Asks whether the relay is still there. */
  isReady: () => Promise<boolean>
  /** Hands over the one-time code of the choice. */
  handOver: (code: string) => Promise<HandOverResult>
  disconnect: () => void
}

/** Greets the window that opened this one. Only a relay of ours answers. */
export function connectToRelay(): PickerRelay {
  const opener = window.opener as Window | null
  let correlation: string | null = null
  let awaited: { type: string; resolve: () => void } | null = null

  const listener = (event: MessageEvent<unknown>) => {
    if (
      opener === null ||
      event.origin !== window.location.origin ||
      event.source !== opener ||
      typeof event.data !== "object" ||
      event.data === null
    ) {
      return
    }
    const message = event.data as { type?: unknown; correlation?: unknown }
    if (message.type === WELCOME) {
      if (typeof message.correlation !== "string") {
        return
      }
      correlation = message.correlation
    }
    if (message.type === awaited?.type) {
      awaited?.resolve()
    }
  }
  window.addEventListener("message", listener)

  const isAnswered = (message: Record<string, string>, type: string) =>
    new Promise<boolean>((resolve) => {
      if (opener === null) {
        resolve(false)
        return
      }
      const timeout = setTimeout(() => resolve(false), ANSWER_TIMEOUT_MS)
      awaited = {
        type,
        resolve: () => {
          clearTimeout(timeout)
          resolve(true)
        },
      }
      opener.postMessage(message, window.location.origin)
    })

  return {
    isReady: () => isAnswered({ type: HELLO }, WELCOME),
    handOver: async (code) => {
      if (correlation === null) {
        return "lost"
      }
      return (await isAnswered({ type: DONE, correlation, code }, RECEIVED)) ? "sent" : "lost"
    },
    disconnect: () => window.removeEventListener("message", listener),
  }
}

/** For a picker that the platform opened in a window of its own: this window posts the choice. */
export function submitHere(code: string, submitPath: string) {
  const form = document.createElement("form")
  form.method = "post"
  form.action = submitPath
  const input = document.createElement("input")
  input.type = "hidden"
  input.name = "code"
  input.value = code
  form.append(input)
  document.body.append(form)
  form.submit()
}
