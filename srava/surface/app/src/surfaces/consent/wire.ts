import { createElement } from "react"
import { type ConsentCard, type ConsentSaid, type ConsentTold, commands } from "@/bindings"
import { measurer } from "@/bridge/measure"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { store } from "@/bridge/store"
import { Consent } from "./Consent"

const say = speaker<ConsentSaid>(commands.consent)
/** The card now shown: `draw` is the host's own number for this exact send,
 * which `drawn` and a click echo back so the host can check either against
 * the report for this exact card, not for whichever the page happened to
 * draw last. A redraw of the same card, such as the one after a refused
 * press, is a fresh send with a new number, so it is answerable again. */
const shown = store<ConsentCard | null>(null)
const measure = measurer(() => document.getElementById("card"), say)

let onEscape: (() => void) | null = null
window.addEventListener("keydown", (event) => {
  if (event.repeat) return
  if (event.key === "Escape") onEscape?.()
})

function View() {
  const card = shown.use()
  if (!card) return createElement("div", { id: "card" })
  return createElement(Consent, {
    key: card.draw,
    card,
    escape: (press) => {
      onEscape = press
    },
    onChoose: (choice) =>
      // Whom the card answers is its tag, never whether it has an id: a
      // JSON-RPC id may itself be null, and goes back exactly as it came.
      card.answers === "agent"
        ? say({ kind: "chose", draw: card.draw, id: card.id, option: choice.id })
        : say({ kind: "grant", draw: card.draw, grant: card.grant, option: choice.id }),
  })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<ConsentTold>((told) => {
    switch (told.kind) {
      case "card":
        shown.set(told.value)
        say({ kind: "drawn", draw: told.value.draw })
        measure()
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
