import { createElement } from "react"
import { type SessionsPanel, type SessionsSaid, type SessionsTold, commands } from "@/bindings"
import { measurer } from "@/bridge/measure"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { store } from "@/bridge/store"
import { Sessions } from "./Sessions"

const say = speaker<SessionsSaid>(commands.sessions)
const shown = store<SessionsPanel | null>(null)
const measure = measurer(() => document.getElementById("card"), say)

// Escape closes the panel. It answers nothing and cancels nothing: a person
// is done looking, which is the only thing this key means here.
window.addEventListener("keydown", (event) => {
  if (event.repeat) return
  if (event.key === "Escape") say({ kind: "close" })
})

function View() {
  const panel = shown.use()
  if (!panel) return createElement("div", { id: "card" })
  return createElement(Sessions, {
    panel,
    onChoose: (id) => say({ kind: "choose", id }),
    onLoad: (id) => say({ kind: "load", id }),
    onNew: () => say({ kind: "new" }),
    onMore: () => say({ kind: "more" }),
    onClose: () => say({ kind: "close" }),
    onAsk: (id, text) => say({ kind: "ask", id, text }),
    onUnview: () => say({ kind: "unview" }),
  })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<SessionsTold>((told) => {
    switch (told.kind) {
      case "panel":
        shown.set(told.value)
        measure()
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
