import { createElement } from "react"
import { commands, type OverlaySaid, type OverlayTold } from "@/bindings"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { type Point, segment } from "./ink"
import { Overlay } from "./Overlay"

const say = speaker<OverlaySaid>(commands.overlay)
let ink: SVGSVGElement | null = null
/** The last position drawn to, so a trail is a line rather than a scatter of
 * dots. Cleared between gestures: the first point of a new drawing has
 * nothing to be joined to. */
let last: Point | null = null

function clear() {
  ink?.replaceChildren()
  last = null
}

// No pointer handlers, deliberately. The sheet takes no pointer event at all:
// every click, drag and hover reaches whatever is underneath it, and
// where the pointer went is watched natively and told to this page. A
// listener here would be this surface being in the way, which is the one
// thing it promises not to be.

function View() {
  return createElement(Overlay, {
    ink: (node: SVGSVGElement | null) => void (ink = node),
  })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<OverlayTold>((told) => {
    switch (told.kind) {
      case "watch":
        clear()
        break
      case "point": {
        const to = { x: told.value.x, y: told.value.y }
        // Joined to the one before it. A gap wider than the hand made is an
        // artefact of how often the pointer is sampled, not of how long the
        // hand took to cross it, so the segment is drawn straight across.
        if (ink && last) segment(ink, last, to)
        last = to
        break
      }
      case "lift":
        // A new stroke: its first point is joined to nothing.
        last = null
        break
      case "withdraw":
        clear()
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
