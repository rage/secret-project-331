// The only script of ours that runs in the platform's frame. It opens the picker in a window of its own
// and submits the one-time code that the window sends back. Must match `pickerRelay.ts` of main-frontend.
;(function () {
  "use strict"

  const HELLO = "lti-picker-hello"
  const WELCOME = "lti-picker-welcome"
  const DONE = "lti-picker-done"
  const RECEIVED = "lti-picker-received"

  const redirect = document.querySelector("#next")
  if (window.top === window.self && redirect) {
    window.location.replace(redirect.href)
    return
  }

  const loginForm = document.querySelector("#open-picker")
  const submitForm = document.querySelector("#submit-content")
  const waiting = document.querySelector("#waiting")
  const blocked = document.querySelector("#blocked")

  // `crypto.randomUUID` does not exist over plain HTTP.
  // oxlint-disable-next-line unicorn/consistent-function-scoping
  const random = function () {
    return Array.from(crypto.getRandomValues(new Uint8Array(16)), function (byte) {
      return byte.toString(16).padStart(2, "0")
    }).join("")
  }

  // The window that may answer, and the value that ties its answer to this page. Used up by one answer.
  let picker = null

  loginForm.addEventListener("submit", function (event) {
    const name = "lti-picker-" + random()
    const opened = window.open("", name)
    blocked.hidden = Boolean(opened)
    waiting.hidden = !opened
    if (!opened) {
      event.preventDefault()
      return
    }
    picker = { window: opened, correlation: random() }
    loginForm.target = name
  })

  window.addEventListener("message", function (event) {
    if (
      picker === null ||
      event.origin !== window.location.origin ||
      event.source !== picker.window ||
      typeof event.data !== "object" ||
      event.data === null
    ) {
      return
    }
    const message = event.data
    if (message.type === HELLO) {
      picker.window.postMessage(
        { type: WELCOME, correlation: picker.correlation },
        window.location.origin,
      )
    } else if (
      message.type === DONE &&
      message.correlation === picker.correlation &&
      typeof message.code === "string"
    ) {
      picker.window.postMessage({ type: RECEIVED }, window.location.origin)
      picker = null
      submitForm.elements.namedItem("code").value = message.code
      submitForm.submit()
    }
  })
})()
