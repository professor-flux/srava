// The settings window's look, pinned: every part's computed style for each
// state a row is drawn in, on both desktops, against a committed file.
// Chromium's numbers: WebKit, which CI runs, cannot launch where the file is
// written, so it skips this.
import { beforeAll, expect, test } from "vitest"
import { server } from "vitest/browser"
import type { SettingsPage } from "@/bindings"
import { frame, mockHost, tell } from "@/test/host"
import { type Look, looksAtRest } from "@/test/looks"
import { onDesktop, type Scheme } from "@/test/scheme"
import { start } from "./wire"

const PARTS = {
  sheet: "#settings",
  title: "#settings > h1",
  sections: "#settings > section",
  "section titles": "#settings > section > h2",
  separator: "#settings > [data-slot=separator]",
  rows: "[data-row]",
  "row titles": "[data-row] [data-slot=item-title]",
  env: "[data-env]",
  "fn note": "[data-fn-note]",
  "chord hint": "[data-chord-hint]",
  outcome: "[data-outcome]",
  "outcome icon": "[data-outcome] svg",
  modifiers: "[data-modifier]",
  "agent choices": "[data-agent-choice]",
  command: "[data-agent-command]",
  ask: "[data-ask]",
  "ask words": "[data-ask] > span",
  "ask buttons": "[data-ask] button",
  folder: "[data-folder]",
  "folder none": "[data-folder] span",
  microphones: "[data-microphone]",
  badge: "[data-microphone] [data-slot=badge]",
  switches: "[data-switch-for]",
}

const page = (over: Partial<SettingsPage> = {}): SettingsPage => ({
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
  choices: { modifiers: ["ctrl", "alt", "shift", "super", "fn"], chordSize: [1, 4], microphones: [] },
  outcome: null,
  ...over,
})

beforeAll(async () => {
  mockHost()
  const root = document.createElement("div")
  root.style.cssText = "width:560px;height:640px;position:relative"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

async function looksIn(scheme: Scheme): Promise<Record<string, Look>> {
  return onDesktop(scheme, async () => {
    const seen: Record<string, Look> = {}
    const shown = async (p: SettingsPage, name: string) => {
      tell({ kind: "page", value: p })
      await frame()
      seen[name] = await looksAtRest(PARTS)
    }
    const at = page().settings
    await shown(page(), "defaults")
    await shown(page({ outcome: { kind: "saved", field: "speakChord" } }), "saved")
    await shown(
      page({
        fromEnv: ["folder"],
        settings: { ...at, folder: "/home/a/work" },
        outcome: { kind: "refused", field: "folder", reason: "That folder cannot be read" },
      }),
      "locked and refused",
    )
    await shown(page({ outcome: { kind: "notApplied", field: "sounds", why: "no audio device" } }), "not applied")
    await shown(
      page({
        settings: { ...at, agent: "my-agent --acp" },
        outcome: { kind: "ask", value: { field: "agent", name: "codex" }, ends: 2 },
      }),
      "custom agent, asked",
    )
    await shown(
      page({
        settings: { ...at, speak: [] },
        choices: { ...page().choices, microphones: [{ id: "m1", name: "Desk mic", missing: true }] },
      }),
      "half a chord, a missing mic",
    )
    return seen
  })
}

test.runIf(server.browser === "chromium")("the settings window draws as its committed look, on both desktops", async () => {
  const all = { light: await looksIn("light"), dark: await looksIn("dark") }
  await expect(`${JSON.stringify(all, null, 2)}\n`).toMatchFileSnapshot("./__looks__/settings.chromium.json")
})
