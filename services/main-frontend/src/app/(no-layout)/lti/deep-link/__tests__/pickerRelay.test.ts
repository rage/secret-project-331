import fs from "fs"
import path from "path"

import { connectToRelay, type PickerRelay, submitHere } from "../pickerRelay"

const ORIGIN = window.location.origin
const EVIL = "https://evil.example"
const RELAY_SCRIPT = fs.readFileSync(
  path.join(process.cwd(), "../headless-lms/server/src/controllers/lti/tool/deep_link_relay.js"),
  "utf8",
)

/** Another window, whose received messages are recorded. */
function otherWindow() {
  const frame = document.createElement("iframe")
  document.body.append(frame)
  const other = frame.contentWindow as Window
  const postMessage = jest.fn()
  other.postMessage = postMessage
  return { other, postMessage }
}

function receive(data: unknown, source: Window, origin = ORIGIN) {
  window.dispatchEvent(new MessageEvent("message", { data, origin, source }))
}

const submit = jest.fn()

beforeAll(() => {
  HTMLFormElement.prototype.submit = submit
  if (!("getRandomValues" in (globalThis.crypto ?? {}))) {
    // oxlint-disable-next-line typescript/no-require-imports
    Object.defineProperty(globalThis, "crypto", { value: require("crypto").webcrypto })
  }
})

beforeEach(() => {
  submit.mockReset()
  document.body.replaceChildren()
})

const loginForm = () => document.querySelector("#open-picker") as HTMLFormElement
const codeField = () => document.querySelector<HTMLInputElement>("input[name=code]")
const press = () => {
  const event = new Event("submit", { cancelable: true })
  loginForm().dispatchEvent(event)
  return event
}

describe("the relay in the platform's frame", () => {
  let messageListener: EventListener | undefined

  function openPicker() {
    document.body.innerHTML = `
      <form id="open-picker"><button>Choose content</button></form>
      <p id="waiting" hidden></p><p id="blocked" hidden></p>
      <form id="submit-content"><input type="hidden" name="code"></form>`
    const picker = otherWindow()
    const open = jest.spyOn(window, "open").mockReturnValue(picker.other)
    const addListener = jest.spyOn(window, "addEventListener")
    // oxlint-disable-next-line typescript/no-implied-eval
    new Function(RELAY_SCRIPT)()
    messageListener = addListener.mock.calls.find(
      ([type]) => type === "message",
    )?.[1] as EventListener
    addListener.mockRestore()
    return { ...picker, open }
  }

  const connect = (picker: ReturnType<typeof openPicker>): string => {
    receive({ type: "lti-picker-hello" }, picker.other)
    const [message, origin] = picker.postMessage.mock.lastCall ?? []
    expect(message.type).toBe("lti-picker-welcome")
    expect(origin).toBe(ORIGIN)
    return message.correlation
  }

  afterEach(() => {
    if (messageListener) {
      window.removeEventListener("message", messageListener)
    }
    jest.restoreAllMocks()
  })

  it("submits the code of its picker once", () => {
    const picker = openPicker()
    press()
    expect(loginForm().target).toBe(picker.open.mock.calls[0]?.[1])
    const correlation = connect(picker)
    const done = { type: "lti-picker-done", correlation, code: "the-code" }
    receive(done, picker.other)
    expect(picker.postMessage).toHaveBeenLastCalledWith({ type: "lti-picker-received" }, ORIGIN)
    expect(codeField()?.value).toBe("the-code")
    expect(submit).toHaveBeenCalledTimes(1)

    receive({ ...done, code: "another" }, picker.other)
    expect(submit).toHaveBeenCalledTimes(1)
    expect(codeField()?.value).toBe("the-code")
  })

  it("ignores other origins, other windows and wrong correlation values", () => {
    const picker = openPicker()
    // Nothing has been opened yet.
    receive({ type: "lti-picker-hello" }, picker.other)
    expect(picker.postMessage).not.toHaveBeenCalled()

    press()
    const stranger = otherWindow()
    receive({ type: "lti-picker-hello" }, picker.other, EVIL)
    receive({ type: "lti-picker-hello" }, stranger.other)
    expect(picker.postMessage).not.toHaveBeenCalled()
    expect(stranger.postMessage).not.toHaveBeenCalled()

    const done = { type: "lti-picker-done", correlation: connect(picker), code: "x" }
    receive(done, picker.other, EVIL)
    receive(done, picker.other, "null")
    receive(done, stranger.other)
    receive({ ...done, correlation: "guess" }, picker.other)
    receive({ ...done, correlation: undefined }, picker.other)
    receive({ ...done, code: 1 }, picker.other)
    receive(null, picker.other)
    receive("lti-picker-done", picker.other)
    expect(submit).not.toHaveBeenCalled()
  })

  it("only listens to the last picker that was opened", () => {
    const first = openPicker()
    press()
    const correlation = connect(first)
    const second = otherWindow()
    first.open.mockReturnValue(second.other)
    press()
    receive({ type: "lti-picker-done", correlation, code: "x" }, first.other)
    receive({ type: "lti-picker-done", correlation, code: "x" }, second.other)
    expect(submit).not.toHaveBeenCalled()
  })

  it("says so when the browser blocks the window", () => {
    const { open } = openPicker()
    open.mockReturnValue(null)
    expect(press().defaultPrevented).toBe(true)
    expect(document.querySelector<HTMLElement>("#blocked")?.hidden).toBe(false)
    expect(document.querySelector<HTMLElement>("#waiting")?.hidden).toBe(true)
  })
})

describe("the picker window", () => {
  let relay: PickerRelay | null = null

  const openedBy = (opener: Window | null) => {
    Object.defineProperty(window, "opener", { value: opener, configurable: true })
    relay = connectToRelay()
    return relay
  }

  afterEach(() => {
    relay?.disconnect()
    jest.useRealTimers()
  })

  it("hands the code to the relay that opened it", async () => {
    const opener = otherWindow()
    const connected = openedBy(opener.other)
    const ready = connected.isReady()
    expect(opener.postMessage).toHaveBeenCalledWith({ type: "lti-picker-hello" }, ORIGIN)
    receive({ type: "lti-picker-welcome", correlation: "abc" }, opener.other)
    await expect(ready).resolves.toBe(true)
    const result = connected.handOver("the-code")
    expect(opener.postMessage).toHaveBeenLastCalledWith(
      { type: "lti-picker-done", correlation: "abc", code: "the-code" },
      ORIGIN,
    )
    receive({ type: "lti-picker-received" }, opener.other)
    await expect(result).resolves.toBe("sent")
  })

  it("ignores a welcome from another origin or window", async () => {
    jest.useFakeTimers()
    const opener = otherWindow()
    const connected = openedBy(opener.other)
    const ready = connected.isReady()
    receive({ type: "lti-picker-welcome", correlation: "abc" }, opener.other, EVIL)
    receive({ type: "lti-picker-welcome", correlation: "abc" }, otherWindow().other)
    receive({ type: "lti-picker-welcome" }, opener.other)
    jest.advanceTimersByTime(5000)
    await expect(ready).resolves.toBe(false)
    await expect(connected.handOver("the-code")).resolves.toBe("lost")
    expect(opener.postMessage).toHaveBeenCalledTimes(1)
  })

  it("asks again each time, and notices that the relay is gone", async () => {
    jest.useFakeTimers()
    const opener = otherWindow()
    const connected = openedBy(opener.other)
    const first = connected.isReady()
    receive({ type: "lti-picker-welcome", correlation: "abc" }, opener.other)
    await expect(first).resolves.toBe(true)
    const second = connected.isReady()
    jest.advanceTimersByTime(5000)
    await expect(second).resolves.toBe(false)
    const result = connected.handOver("the-code")
    receive({ type: "lti-picker-received" }, opener.other, EVIL)
    jest.advanceTimersByTime(5000)
    await expect(result).resolves.toBe("lost")
  })

  it("is not ready without an opener", async () => {
    await expect(openedBy(null).isReady()).resolves.toBe(false)
  })

  it("can post the choice itself", () => {
    submitHere("the-code", "/submit")
    expect(submit).toHaveBeenCalledTimes(1)
    const form = submit.mock.contexts[0] as HTMLFormElement
    expect(form.getAttribute("action")).toBe("/submit")
    expect(new FormData(form).get("code")).toBe("the-code")
  })
})
