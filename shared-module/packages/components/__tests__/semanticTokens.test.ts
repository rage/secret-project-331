import { contrastRatio } from "../../common/src/utils/color"
import "../src/styles/tokens"

const TONES = [
  "progress",
  "missing",
  "success",
  "warning",
  "danger",
  "neutral",
  "info",
  "muted",
] as const

const SURFACES = ["--surface-page", "--surface-card", "--surface-raised"] as const

function rootDeclarations(): CSSStyleDeclaration {
  const sheet = document.styleSheets[0]
  const rule = sheet && Array.from(sheet.cssRules).find((r) => r.cssText.startsWith(":root"))
  if (!(rule instanceof CSSStyleRule)) {
    throw new TypeError("tokensGlobal did not inject a :root rule")
  }
  return rule.style
}

/** Follows `var(--x)` references down to the palette's hex value. */
function resolveColor(name: string): string {
  let value = rootDeclarations().getPropertyValue(name).trim()
  for (let depth = 0; depth < 5 && value.startsWith("var("); depth++) {
    value = rootDeclarations().getPropertyValue(value.slice(4, -1)).trim()
  }
  return value
}

const contrast = (a: string, b: string): number =>
  contrastRatio(resolveColor(a), resolveColor(b)) ?? 0

describe("semantic color roles", () => {
  test.each([
    "--text-default",
    "--text-muted",
    "--surface-page",
    "--surface-card",
    "--surface-raised",
    "--surface-emphasis",
    "--border-divider",
    "--border-card",
    "--border-raised",
    "--border-emphasis",
    "--border-indicator",
    ...TONES.flatMap((tone) => ["fill", "border", "text"].map((part) => `--tone-${tone}-${part}`)),
  ])("%s points at a palette step", (name) => {
    expect(rootDeclarations().getPropertyValue(name)).toMatch(/^var\(--color-[a-z]+-\d+\)$/)
  })

  test.each(["--text-default", "--text-muted"])("%s is AA text on every surface", (text) => {
    for (const surface of [...SURFACES, "--surface-emphasis"]) {
      expect(contrast(text, surface)).toBeGreaterThanOrEqual(4.5)
    }
  })

  test("the indicator border is 3:1 on every surface", () => {
    for (const surface of SURFACES) {
      expect(contrast("--border-indicator", surface)).toBeGreaterThanOrEqual(3)
    }
  })

  test.each(["--meter-track", "--tone-progress-track", "--tone-missing-fill"])(
    "the missing zone's edge is 3:1 on %s",
    (background) => {
      expect(contrast("--tone-missing-border", background)).toBeGreaterThanOrEqual(3)
    },
  )

  test.each(["--meter-track", "--tone-progress-track"])(
    "the progress fill is 3:1 on %s and on the missing zone over it",
    (track) => {
      expect(contrast("--tone-progress-fill", track)).toBeGreaterThanOrEqual(3)
      expect(contrast("--tone-progress-fill", "--tone-missing-fill")).toBeGreaterThanOrEqual(3)
    },
  )

  test("a disabled bar's fill is 3:1 on its track", () => {
    expect(contrast("--tone-muted-border", "--tone-muted-fill")).toBeGreaterThanOrEqual(3)
  })

  test.each(TONES)("%s text is AA on its fill", (tone) => {
    expect(contrast(`--tone-${tone}-text`, `--tone-${tone}-fill`)).toBeGreaterThanOrEqual(4.5)
  })

  test.each(TONES)("%s border is 3:1 on every surface", (tone) => {
    for (const surface of SURFACES) {
      expect(contrast(`--tone-${tone}-border`, surface)).toBeGreaterThanOrEqual(3)
    }
  })

  test.each(TONES.filter((tone) => tone !== "progress"))(
    "%s text is AA on every surface",
    (tone) => {
      for (const surface of SURFACES) {
        expect(contrast(`--tone-${tone}-text`, surface)).toBeGreaterThanOrEqual(4.5)
      }
    },
  )
})

describe("type, spacing and layout roles", () => {
  test.each(["page-title", "section-heading", "card-title", "subheading", "label", "body", "meta"])(
    "%s takes its size from the type scale",
    (role) => {
      expect(rootDeclarations().getPropertyValue(`--type-${role}-size`)).toMatch(
        /^var\(--font-size-[\d-]+\)$/,
      )
    },
  )

  test.each([
    "--card-padding",
    "--card-padding-compact",
    "--card-gap",
    "--card-gap-compact",
    "--section-content-gap",
    "--section-gap",
    "--layout-column-gap",
  ])("%s takes its value from the spacing scale", (name) => {
    expect(rootDeclarations().getPropertyValue(name)).toMatch(/^var\(--space-[\d-]+\)$/)
  })

  test("layout widths", () => {
    const root = rootDeclarations()
    expect(root.getPropertyValue("--layout-page-max-width")).toBe("1440px")
    expect(root.getPropertyValue("--layout-side-column-width")).toBe("280px")
    expect(root.getPropertyValue("--layout-form-max-width")).toBe("720px")
  })
})
