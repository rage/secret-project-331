import { refusalFromUrl, returnUrlFromCookie } from "../launchErrors"

describe("a refused launch in the URL", () => {
  it("shows what the backend says", () => {
    const reference = "6b3c1f0e-8f3c-4f0e-9a51-0c6f3c1d2e4f"
    expect(refusalFromUrl("target_not_published", "content", reference)).toEqual({
      error_code: "target_not_published",
      problem: "content",
      reference_id: reference,
    })
  })

  it.each(["", "toString", "call this number"])("shows no other text (%s)", (text) => {
    expect(refusalFromUrl(text, text, text)).toEqual({
      error_code: "internal_error",
      problem: "internal",
      reference_id: null,
    })
  })
})

const setCookie = (value: string) => {
  document.cookie = `lti_back=${value}`
}

describe("the way back of a refused launch", () => {
  afterEach(() => {
    document.cookie = "lti_back=; max-age=0"
  })

  it("is a web address", () => {
    expect(returnUrlFromCookie()).toBeNull()
    for (const url of ["https://lms.example/course?id=7&back=1", "http://lms.example/"]) {
      setCookie(encodeURIComponent(url))
      expect(returnUrlFromCookie()).toBe(url)
    }
  })

  it.each(["javascript:alert(1)", "data:text/html,x", "/course", "call this number"])(
    "is not %s",
    (value) => {
      setCookie(encodeURIComponent(value))
      expect(returnUrlFromCookie()).toBeNull()
    },
  )

  it("is not a value that cannot be decoded", () => {
    setCookie("https%3A%2F%2Flms.example%2F%")
    expect(returnUrlFromCookie()).toBeNull()
  })
})
