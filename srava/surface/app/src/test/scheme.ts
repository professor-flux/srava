// The desktop's appearance, as a page test sets it: the browser's own
// `prefers-color-scheme`, emulated by the `scheme` command
// (`vitest.config.ts`), so the page's stylesheet sees what the app's would.
import { commands } from "vitest/browser"
import { frame } from "./host"

export type Scheme = "light" | "dark"

declare module "vitest/browser" {
  interface BrowserCommands {
    scheme: (scheme: Scheme) => Promise<void>
  }
}

/** Runs `look` on a desktop in `scheme`, then puts the light one back. */
export async function onDesktop<T>(scheme: Scheme, look: () => T | Promise<T>): Promise<T> {
  await commands.scheme(scheme)
  await frame()
  try {
    return await look()
  } finally {
    await commands.scheme("light")
  }
}

/** A CSS colour as the browser paints it, as straight sRGB channels 0–1
 * and its alpha. */
const painted = (colour: string) => {
  const canvas = new OffscreenCanvas(1, 1)
  const pen = canvas.getContext("2d") as OffscreenCanvasRenderingContext2D
  pen.fillStyle = colour
  pen.fillRect(0, 0, 1, 1)
  const [r = 0, g = 0, b = 0, a = 0] = pen.getImageData(0, 0, 1, 1).data
  return { rgb: [r, g, b].map((c) => c / 255), alpha: a / 255 }
}

/** The colour actually behind `el`: the nearest ancestor that paints one. */
export function groundOf(el: Element): string {
  for (let at: Element | null = el; at; at = at.parentElement) {
    const bg = getComputedStyle(at).backgroundColor
    if (painted(bg).alpha > 0) return bg
  }
  return getComputedStyle(document.documentElement).backgroundColor
}

/** WCAG 2's contrast ratio between two opaque colours. */
export function contrast(a: string, b: string): number {
  const lum = (colour: string) => {
    const [r = 0, g = 0, bl = 0] = painted(colour).rgb.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl
  }
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x) as [number, number]
  return (hi + 0.05) / (lo + 0.05)
}
