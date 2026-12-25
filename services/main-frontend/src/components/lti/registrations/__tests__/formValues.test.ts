import type { LtiToolRegistration } from "@/generated/api/types.generated"

import {
  addedOrigins,
  hasExactlyOneKey,
  platformStatus,
  scopeKey,
  splitLines,
  toolToForm,
  toolToPayload,
} from "../formValues"

describe("registration form values", () => {
  it("takes one redirect URI per line", () => {
    expect(splitLines(" https://a.example.com \n\n https://b.example.com\n")).toEqual([
      "https://a.example.com",
      "https://b.example.com",
    ])
  })

  it("wants a key set URL or a key, not both", () => {
    expect(hasExactlyOneKey({ jwks_url: "https://a.example.com", public_key_pem: " " })).toBe(true)
    expect(hasExactlyOneKey({ jwks_url: "", public_key_pem: "key" })).toBe(true)
    expect(hasExactlyOneKey({ jwks_url: "", public_key_pem: "" })).toBe(false)
    expect(hasExactlyOneKey({ jwks_url: "x", public_key_pem: "y" })).toBe(false)
  })

  it("sends only checked scopes that were shown", () => {
    const [score, lineItems, other] = ["a/score", "a/lineitem.readonly", "a/other"]
    const payload = toolToPayload(
      {
        ...toolToForm([score, lineItems]),
        scopes: { [scopeKey(score)]: true, [scopeKey(other)]: true },
      },
      [score, lineItems],
    )
    expect(payload.allowed_scopes).toEqual([score])
    expect(payload.share_name).toBe(false)
  })

  it("ticks the scopes a tool has", () => {
    const tool = {
      redirect_uris: [],
      allowed_scopes: ["b"],
    } as unknown as LtiToolRegistration
    expect(toolToForm(["a/score", "b"], tool).scopes).toEqual({ a_score: false, b: true })
  })

  it("keeps the custom parameters of a tool as they are", () => {
    const parameters = { tenant: "a=b", empty: "", padded: " 1 " }
    const tool = {
      redirect_uris: [],
      allowed_scopes: [],
      custom_parameters: parameters,
    } as unknown as LtiToolRegistration
    expect(toolToPayload(toolToForm([], tool), []).custom_parameters).toEqual(parameters)
  })

  it("tells the two waiting states apart", () => {
    const draft = {
      id: "1",
      created_at: "",
      updated_at: "",
      name: "Moodle",
      state: "pending" as const,
      extra_origins: [],
    }
    expect(platformStatus(draft)).toBe("waiting_for_platform")
    expect(platformStatus({ ...draft, issuer: "https://moodle.example.com" })).toBe(
      "waiting_for_approval",
    )
    expect(platformStatus({ ...draft, state: "inactive" })).toBe("inactive")
  })
})

describe("addedOrigins", () => {
  it("lists only addresses on origins that were not allowed", () => {
    expect(
      addedOrigins(["https://a.example"], ["https://a.example/", "https://b.example"]),
    ).toEqual(["https://b.example"])
  })
})
