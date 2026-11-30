// A page's look as numbers: the computed style of each named part, so a
// change that moves where its classes are written is held to drawing the
// same. Read once the page has come to rest and its face has loaded.
const PROPERTIES = [
  "display", "position", "width", "height",
  "margin-top", "margin-right", "margin-bottom", "margin-left",
  "padding-top", "padding-right", "padding-bottom", "padding-left",
  "row-gap", "column-gap", "text-align",
  "color", "background-color", "background-clip", "opacity", "box-shadow",
  "border-top-width", "border-right-width", "border-bottom-width", "border-left-width",
  "border-top-color", "border-right-color", "border-bottom-color", "border-left-color",
  "border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius",
  "font-family", "font-size", "font-weight", "font-style", "line-height", "letter-spacing",
  "direction", "unicode-bidi",
  "white-space", "overflow-wrap", "word-break", "text-overflow", "-webkit-line-clamp",
  "overflow-x", "overflow-y", "list-style-type", "object-fit",
  "cursor", "outline-style", "transition-property", "transition-duration", "transition-timing-function",
] as const

export type Look = Record<string, Record<string, string>[]>

/** Every element each selector finds, in document order, as its computed style. */
export function looksOf(parts: Record<string, string>): Look {
  const out: Look = {}
  for (const [name, selector] of Object.entries(parts)) {
    out[name] = [...document.querySelectorAll(selector)].map((el) => {
      const style = getComputedStyle(el)
      return Object.fromEntries(PROPERTIES.map((p) => [p, style.getPropertyValue(p)]))
    })
  }
  return out
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms))

/** `looksOf`, once nothing it reads is still moving: no finite animation
 * running, and the same numbers on three reads in a row. A part fading in
 * on a spring is never caught mid-way. */
export async function looksAtRest(parts: Record<string, string>): Promise<Look> {
  const running = () => document.getAnimations().some((a) => a.playState === "running" && Number.isFinite(a.effect?.getComputedTiming().endTime))
  let last = ""
  for (let same = 0, tries = 0; same < 3; tries++) {
    if (tries > 200) throw new Error("the page never came to rest")
    await pause(50)
    const now = running() ? "" : JSON.stringify(looksOf(parts))
    same = now !== "" && now === last ? same + 1 : 0
    last = now
  }
  return looksOf(parts)
}
