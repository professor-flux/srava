import { beforeAll, beforeEach, expect, test } from "vitest"
import type { SettingsPage } from "@/bindings"
import { frame, mockHost, type Posted, tell } from "@/test/host"
import { start } from "./wire"

let posted: Posted[]

const MAC = ["ctrl", "alt", "shift", "super", "fn"]
const LINUX = ["ctrl", "alt", "shift", "super"]

/** A page as macOS shows it with the defaults, over which a test lays what it is about. */
const pageOf = (over: Partial<SettingsPage> = {}): SettingsPage => ({
  settings: {
    speak: ["fn"],
    type: ["shift", "fn"],
    agent: "claude",
    folder: null,
    microphone: null,
    sounds: true,
    launchAtLogin: false,
  },
  fromEnv: [],
  choices: { modifiers: MAC, chordSize: [1, 4], microphones: [] },
  outcome: null,
  ...over,
})

const draw = (page: SettingsPage) => tell({ kind: "page", value: page })
const one = <T extends Element = HTMLElement>(selector: string) => {
  const found = document.querySelector<T>(selector)
  expect(found, selector).not.toBeNull()
  return found as T
}
const modifier = (row: "speakChord" | "typeChord", word: string) =>
  one<HTMLButtonElement>(`[data-chord=${row}] [data-modifier=${word}]`)
const said = () => posted.map((p) => p.said)
const lastSaid = () => posted.at(-1)?.said
/** A click, and the post it makes. */
const click = async (element: HTMLElement) => {
  element.click()
  await frame()
}

beforeAll(async () => {
  posted = mockHost()
  const root = document.createElement("div")
  root.style.cssText = "width:560px;height:640px;position:relative"
  document.body.append(root)
  await start(root)
})

beforeEach(() => {
  posted.length = 1
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

test("a kind that is not the settings window's changes nothing", () => {
  draw(pageOf())
  tell({ kind: "card", value: { heading: "not mine" } })
  expect(document.querySelector("#settings")).not.toBeNull()
  expect(document.querySelector("[data-row=speakChord]")).not.toBeNull()
})

test("a chord toggle sends the whole new set", async () => {
  draw(pageOf())
  expect(modifier("speakChord", "fn").getAttribute("aria-pressed")).toBe("true")
  await click(modifier("speakChord", "shift"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "speakChord", modifiers: ["shift", "fn"] } })

  // The type chord sends its own field.
  await click(modifier("typeChord", "fn"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "typeChord", modifiers: ["shift"] } })
})

const LINUX_PAGE = () =>
  pageOf({
    settings: { ...pageOf().settings, speak: ["ctrl", "alt"], type: ["ctrl", "shift"] },
    choices: { modifiers: LINUX, chordSize: [2, 2], microphones: [] },
  })

test("on Linux a chord changes by dropping one modifier and picking another", async () => {
  draw(LINUX_PAGE())
  const before = said().length
  await click(modifier("speakChord", "ctrl"))
  expect(said().length).toBe(before)
  expect(one("[data-row=speakChord] [data-chord-hint]").textContent).toBe("Pick 2 modifiers")
  await click(modifier("speakChord", "super"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "speakChord", modifiers: ["alt", "super"] } })
  expect(document.querySelector("[data-row=speakChord] [data-chord-hint]")).toBeNull()
})

test("a new page from the host replaces the draft", async () => {
  draw(LINUX_PAGE())
  await click(modifier("speakChord", "ctrl"))
  draw({ ...LINUX_PAGE(), outcome: { kind: "refused", field: "speakChord", reason: "no" } })
  expect(modifier("speakChord", "ctrl").getAttribute("aria-pressed")).toBe("true")
  expect(document.querySelector("[data-chord-hint]")).toBeNull()
})

test("a toggle past the maximum is disabled", async () => {
  draw(LINUX_PAGE())
  expect(modifier("speakChord", "shift").disabled).toBe(true)
  expect(modifier("speakChord", "super").disabled).toBe(true)
  expect(modifier("speakChord", "ctrl").disabled).toBe(false)
  await click(modifier("speakChord", "ctrl"))
  expect(modifier("speakChord", "super").disabled).toBe(false)
})

test("on macOS a chord of four cannot gain another, and one of one can be dropped to pick again", async () => {
  draw(pageOf({ settings: { ...pageOf().settings, speak: ["fn"], type: ["ctrl", "alt", "shift", "super"] } }))
  expect(modifier("typeChord", "fn").disabled).toBe(true)
  expect(modifier("typeChord", "ctrl").disabled).toBe(false)
  expect(modifier("speakChord", "fn").disabled).toBe(false)
  const before = said().length
  await click(modifier("speakChord", "fn"))
  expect(said().length).toBe(before)
  expect(one("[data-row=speakChord] [data-chord-hint]").textContent).toBe("Pick 1 modifier")
})

test("an agent change is confirmed before it is sent as confirm", async () => {
  draw(pageOf())
  await click(one("[data-agent-choice=codex]"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "agent", name: "codex" } })

  draw(pageOf({ outcome: { kind: "ask", value: { field: "agent", name: "codex" }, ends: 2 } }))
  expect(one("[data-ask]").textContent).toContain("Switching ends 2 open sessions")
  const before = said().length
  await click(one("[data-switch]"))
  expect(said().length).toBe(before + 1)
  expect(lastSaid()).toMatchObject({ kind: "confirm", value: { field: "agent", name: "codex" } })
})

test("cancelling the question sends nothing and puts it away", async () => {
  draw(pageOf({ outcome: { kind: "ask", value: { field: "agent", name: "codex" }, ends: 1 } }))
  expect(one("[data-ask]").textContent).toContain("Switching ends 1 open session")
  const before = said().length
  await click(one("[data-cancel]"))
  expect(document.querySelector("[data-ask]")).toBeNull()
  expect(said().length).toBe(before)
})

test("a blank custom command is not sent and is told to be empty", async () => {
  draw(pageOf())
  await click(one("[data-agent-choice=custom]"))
  const input = one<HTMLInputElement>("[data-agent-command]")
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))
  await frame()
  expect(posted).toHaveLength(1)
  expect(one("[data-command-hint]").textContent).toContain("empty")
})

test("a custom agent is sent on Enter", async () => {
  draw(pageOf({ settings: { ...pageOf().settings, agent: "my-agent --acp" } }))
  const input = one<HTMLInputElement>("[data-agent-command]")
  expect(input.value).toBe("my-agent --acp")
  expect(one("[data-agent-choice=custom]").getAttribute("aria-pressed")).toBe("true")
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))
  await frame()
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "agent", name: "my-agent --acp" } })
})

test("an overridden field is shown locked", () => {
  draw(pageOf({ fromEnv: ["agent"] }))
  for (const control of document.querySelectorAll<HTMLButtonElement>("[data-agent-choice]")) {
    expect(control.disabled, control.textContent ?? "").toBe(true)
  }
  expect(one("[data-row=agent]").textContent).toContain("SRAVA_AGENT")

  draw(pageOf({ fromEnv: ["folder"], settings: { ...pageOf().settings, folder: "/work" } }))
  expect(one<HTMLButtonElement>("[data-choose]").disabled).toBe(true)
  expect(one<HTMLButtonElement>("[data-clear]").disabled).toBe(true)
  expect(one("[data-row=folder]").textContent).toContain("SRAVA_CWD")
})

test("a Fn chord on macOS shows the globe-key note", () => {
  draw(pageOf())
  expect(one("[data-fn-note]").textContent).toContain("Do Nothing")
  draw(pageOf({ settings: { ...pageOf().settings, speak: ["ctrl"], type: ["shift"] } }))
  expect(document.querySelector("[data-fn-note]")).toBeNull()
  // Linux offers no Fn, so there is nothing to say about it.
  draw(pageOf({ choices: { modifiers: LINUX, chordSize: [2, 2], microphones: [] } }))
  expect(document.querySelector("[data-fn-note]")).toBeNull()
})

test("the folder is chosen by the host and cleared by the page", async () => {
  draw(pageOf({ settings: { ...pageOf().settings, folder: "/work/app" } }))
  expect(one("[data-folder]").textContent).toBe("/work/app")
  await click(one("[data-choose]"))
  expect(lastSaid()).toMatchObject({ kind: "pickFolder" })
  await click(one("[data-clear]"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "folder", path: null } })
  draw(pageOf())
  expect(document.querySelector("[data-clear]")).toBeNull()
})

test("a saved microphone that is gone is shown as not connected", async () => {
  draw(
    pageOf({
      settings: { ...pageOf().settings, microphone: { id: "gone", name: "Desk mic" } },
      choices: {
        modifiers: MAC,
        chordSize: [1, 4],
        microphones: [
          { id: "usb", name: "USB mic", missing: false },
          { id: "gone", name: "Desk mic", missing: true },
        ],
      },
    }),
  )
  expect(one("[data-microphone=gone]").textContent).toContain("(not connected)")
  expect(one("[data-microphone=gone]").getAttribute("aria-pressed")).toBe("true")
  expect(one("[data-microphone=usb]").textContent).not.toContain("(not connected)")
  await click(one("[data-microphone=usb]"))
  expect(lastSaid()).toMatchObject({
    kind: "set",
    value: { field: "microphone", microphone: { id: "usb", name: "USB mic" } },
  })
  await click(one("[data-microphone=default]"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "microphone", microphone: null } })
})

test("sounds and launch at login are toggled", async () => {
  draw(pageOf())
  await click(one("[data-switch-for=sounds]"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "sounds", on: false } })
  await click(one("[data-switch-for=launchAtLogin]"))
  expect(lastSaid()).toMatchObject({ kind: "set", value: { field: "launchAtLogin", on: true } })
})

test("each outcome is said on its own row", () => {
  draw(pageOf({ outcome: { kind: "saved", field: "sounds" } }))
  expect(one("[data-row=sounds] [data-outcome=saved]").textContent).toContain("Saved")
  expect(document.querySelectorAll("[data-outcome]")).toHaveLength(1)

  draw(pageOf({ outcome: { kind: "refused", field: "folder", reason: "the folder must be an absolute path" } }))
  expect(one("[data-row=folder] [data-outcome=refused]").textContent).toBe("the folder must be an absolute path")

  draw(pageOf({ outcome: { kind: "notApplied", field: "launchAtLogin", why: "no permission" } }))
  expect(one("[data-row=launchAtLogin] [data-outcome=notApplied]").textContent).toContain("no permission")
})

test("Escape puts the window away", async () => {
  draw(pageOf())
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))
  await frame()
  expect(lastSaid()).toMatchObject({ kind: "close" })
})

test("a folder path and a device name are text, never markup", () => {
  const hostile = "<" + "img src=x onerror=alert(1)>"
  draw(pageOf({ settings: { ...pageOf().settings, folder: hostile } }))
  expect(one("[data-folder]").querySelector("img")).toBeNull()
  expect(one("[data-folder]").textContent).toBe(hostile)
})
