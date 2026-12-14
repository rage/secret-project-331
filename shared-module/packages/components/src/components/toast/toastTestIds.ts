import type { ToastTone } from "./toastQueue"

/** On every toast. */
export const TOAST_TEST_ID = "toast-notification"

/** On the text of a toast of the given tone: `toast-notification-success`. */
export const toastTextTestId = (tone: ToastTone): string => `${TOAST_TEST_ID}-${tone}`

/** On the title of a toast of the given tone. */
export const toastTitleTestId = (tone: ToastTone): string => `${TOAST_TEST_ID}-${tone}-title`

/** On the description of a toast of the given tone. */
export const toastDescriptionTestId = (tone: ToastTone): string =>
  `${TOAST_TEST_ID}-${tone}-message`
