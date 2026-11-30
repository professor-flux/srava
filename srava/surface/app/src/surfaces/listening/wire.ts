import { createElement } from "react"
import { commands, type ListeningFrame, type ListeningSaid, type ListeningTold } from "@/bindings"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { store } from "@/bridge/store"
import { Listening } from "./Listening"

const say = speaker<ListeningSaid>(commands.listening)
const frame = store<ListeningFrame>({ line: "", bars: [3, 3, 3], open: false })
let span: HTMLSpanElement | null = null

/** The natural width of the line, from the inline span: at once, after a
 * frame, and once the fonts settle. */
function measure() {
  const post = () => say({ kind: "span", line: span?.getBoundingClientRect().width ?? 0 })
  post()
  requestAnimationFrame(post)
  void document.fonts.ready.then(post)
}

function View() {
  return createElement(Listening, { frame: frame.use(), span: (n) => void (span = n) })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<ListeningTold>((told) => {
    switch (told.kind) {
      case "frame":
        frame.set(told.value)
        measure()
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
