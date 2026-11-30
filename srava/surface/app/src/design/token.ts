// A page-only token read where a script needs it as a number: a length in
// px, a duration in ms. The value lives in tokens.css alone.
const root = () => getComputedStyle(document.documentElement)

// Each reader checks its own unit, so a token declared in the wrong one —
// `0.18s` where `180ms` was meant — is caught here, loudly, rather than
// silently read as a number a thousand times too small.
function unit(name: string, suffix: "px" | "ms"): number {
  const value = root().getPropertyValue(name).trim()
  if (!value.endsWith(suffix)) {
    throw new Error(`${name} is "${value}", not a ${suffix} token`)
  }
  return Number.parseFloat(value)
}

export const px = (name: string) => unit(name, "px")
export const ms = (name: string) => unit(name, "ms")
