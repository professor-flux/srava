import { createElement } from "react"
import { type AnswerSaid, type AnswerScreen, type AnswerTold, commands } from "@/bindings"
import { measurer } from "@/bridge/measure"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { store } from "@/bridge/store"
import { Answer } from "./Answer"
import { type Reading, reading, sameReading } from "./reading"

const say = speaker<AnswerSaid>(commands.answer)
const state = store<{ screen: AnswerScreen | null; field: { text: string } | null }>({ screen: null, field: null })
const measure = measurer(() => document.getElementById("card"), say)
let scroller: HTMLDivElement | null = null
let onFace: Reading | null = null
// The last draw shown: an older one arriving after a newer one is dropped,
// so two racing redraws can never leave the older on screen. Never reset by
// `closeField` — a screen shown again after the field closes is not newer.
let lastDrawn = 0

window.addEventListener("keydown", (event) => {
  // A held key repeating is not a press: an Escape held to decline a
  // question would go on to dismiss the answer the keyboard returns to.
  if (event.repeat) return
  if (event.key === "Escape") say({ kind: "dismissed" })
})

function View() {
  const { screen, field } = state.use()
  return createElement(Answer, { screen, field, say, body: (node) => void (scroller = node) })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<AnswerTold>((told) => {
    switch (told.kind) {
      case "screen": {
        const screen: AnswerScreen = told.value
        if (screen.drawn <= lastDrawn) return
        lastDrawn = screen.drawn
        const now = reading(screen)
        const keep = sameReading(onFace, now) ? (scroller?.scrollTop ?? 0) : 0
        state.set({ screen, field: null })
        onFace = now
        if (scroller) scroller.scrollTop = keep
        measure()
        break
      }
      case "openField":
        // A new value each time, so text the field already held is set
        // again only where it differs (`Field`).
        state.set({ screen: state.get().screen, field: { text: told.value } })
        measure()
        break
      case "closeField":
        state.set({ screen: null, field: null })
        onFace = null
        measure()
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
