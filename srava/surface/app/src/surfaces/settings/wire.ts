import { createElement } from "react"
import { commands, type SettingsPage, type SettingsSaid, type SettingsTold } from "@/bindings"
import { mountSurface } from "@/bridge/mount"
import { receive } from "@/bridge/receive"
import { speaker } from "@/bridge/say"
import { store } from "@/bridge/store"
import { Settings } from "./Settings"

const say = speaker<SettingsSaid>(commands.settings)
const shown = store<SettingsPage | null>(null)

// Escape puts the window away. It changes nothing: each edit was applied
// the moment it was made.
window.addEventListener("keydown", (event) => {
  if (event.repeat) return
  if (event.key === "Escape") say({ kind: "close" })
})

function View() {
  const page = shown.use()
  if (!page) return createElement("div", { id: "settings" })
  return createElement(Settings, {
    page,
    onSet: (value) => say({ kind: "set", value }),
    onConfirm: (value) => say({ kind: "confirm", value }),
    onPickFolder: () => say({ kind: "pickFolder" }),
  })
}

export async function start(root: HTMLElement) {
  mountSurface(root, createElement(View))
  receive<SettingsTold>((told) => {
    switch (told.kind) {
      case "page":
        shown.set(told.value)
        break
      default:
      // Not this window's to hear: dropped.
    }
  })
  say({ kind: "ready" })
}
