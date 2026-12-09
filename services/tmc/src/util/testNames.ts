/** `ClassNameTest: test_1_method_name`, the shape tmc-langs gives Python unittest results. */
const PYTHON_TEST_NAME = /^([A-Z][A-Za-z0-9]*): test_(\w+)$/

/** An acronym stays one word; any other capital starts a new one. */
const CLASS_NAME_WORD = /[A-Z]+(?![a-z])|[A-Z][a-z0-9]*|[a-z0-9]+/g

/**
 * A test's name as a student can read it: `NimiKahdestiTest: test_1_kysyy_nimea` becomes
 * `Nimi kahdesti: kysyy nimea`. A name of any other shape is returned unchanged. Identifiers are
 * ASCII, so letters such as ä cannot be restored.
 */
export function readableTestName(name: string): string {
  const match = PYTHON_TEST_NAME.exec(name)
  if (match === null) {
    return name
  }
  const [, className = "", methodName = ""] = match
  const subject =
    className.endsWith("Test") && className !== "Test" ? className.slice(0, -4) : className
  const words = (subject.match(CLASS_NAME_WORD) ?? []).map((word, index) =>
    // Acronyms keep their capitals; the first word keeps its own.
    index === 0 || (word.length > 1 && word === word.toUpperCase()) ? word : word.toLowerCase(),
  )
  const action = methodName
    .replace(/^\d+_(?=.)/, "")
    .replaceAll("_", " ")
    .trim()
  return action === "" ? name : `${words.join(" ")}: ${action}`
}
