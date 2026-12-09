/** A link the host made for the student to share their answer. */
export interface PasteLink {
  url: string
  /** Names the link when asking the host to remove it. */
  pasteId: string
}

/** Why the host made or removed no link; `message` is already localized, or empty. */
export class PasteError extends Error {
  public retryAfterSeconds: number | null

  public constructor(message: string, retryAfterSeconds: number | null) {
    super(message)
    this.name = "PasteError"
    this.retryAfterSeconds = retryAfterSeconds
  }
}
