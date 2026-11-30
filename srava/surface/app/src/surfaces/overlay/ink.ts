// The overlay's trail, and nothing else. It converts nothing into capture
// pixels; that happens once, in screens::overlay::drawn_on_sheet.
import type { OverlayTold } from "@/bindings"

export type Point = Extract<OverlayTold, { kind: "point" }>["value"]

/** One segment of the trail. The CSS animation (`--trail-ms`) does the
 * fading and says when it is done; this only stops the document growing for
 * the length of a long stroke. What fades is what a person sees, never what
 * is reported. */
export function segment(ink: SVGSVGElement, from: Point, to: Point) {
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path")
  path.setAttribute("d", `M${from.x} ${from.y} L${to.x} ${to.y}`)
  path.setAttribute("class", "trail")
  path.addEventListener("animationend", () => path.remove(), { once: true })
  ink.append(path)
}
