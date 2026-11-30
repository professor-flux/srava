// The answer card's look, pinned, as the sessions panel's is
// (sessions/looks.test.tsx): every part's computed style in every face it
// draws, on both desktops, against a committed file. Chromium's numbers.
import { beforeAll, expect, test } from "vitest"
import { server } from "vitest/browser"
import type { AnswerScreen } from "@/bindings"
import { frame, mockHost, tell } from "@/test/host"
import { type Look, looksAtRest } from "@/test/looks"
import { onDesktop, type Scheme } from "@/test/scheme"
import { start } from "./wire"

const PARTS = {
  card: "#card",
  bar: "#card > div:first-child",
  close: "#close",
  "close icon": "#close svg",
  pane: "#card > div:nth-child(2)",
  "heading room": "#card > div:nth-child(2) > div:first-child",
  "heading rule": "#card > div:nth-child(2) > div:first-child > div",
  heading: "#heading",
  body: "#body",
  face: "#body [data-face]",
  blocks: "#body [data-face] > *",
  "list items": "#body [data-face] li",
  "inline code": "#body [data-face] code",
  strong: "#body [data-face] strong",
  link: "#body [data-span=link] > span",
  "code block": "#body [data-block=code]",
  copy: "#body [data-copy]",
  "copy icon": "#body [data-copy] svg",
  "table rows": "#body [data-block=table] tr",
  "table cells": "#body [data-block=table] th, #body [data-block=table] td",
  note: "#body [data-slot=alert]",
  "note words": "#body [data-slot=alert-description]",
  expand: "[data-expand]",
  "expand icon": "[data-expand] svg",
  working: "[data-working]",
  turning: "[data-turning]",
  group: "[data-slot=input-group]",
  field: "[data-field]",
  key: "[data-slot=kbd]",
}

const t = (text: string) => ({ span: "text" as const, text })
let n = 0
const screen = (over: Partial<AnswerScreen>): AnswerScreen =>
  ({ heading: "why does the panel flicker when it opens?", reply: 1, face: { kind: "nothing" }, working: null, drawn: ++n, ...over }) as AnswerScreen
const FINISHED = screen({
  face: {
    kind: "finished",
    blocks: [
      { block: "para", spans: [t("The window is shown "), { span: "strong", text: "before" }, t(" the page draws.")] },
      { block: "para", spans: [t("See "), { span: "link", text: "the docs", url: "https://example.com" }, t(" and "), { span: "code", text: "show()" }, t(".")] },
      { block: "heading", spans: [t("Fix")] },
      { block: "list", ordered: true, items: [[t("Measure before showing")], [t("Show on the "), { span: "emph", text: "first" }, t(" measurement")]] },
      { block: "list", ordered: false, items: [[t("macOS")], [t("Linux")]] },
      { block: "code", text: "surface.show_after(measured)", copy: "surface.show_after(measured)" },
      { block: "table", header: [[t("host")], [t("flickers")]], rows: [[[t("macOS")], [t("yes")]], [[t("Linux")], [t("no")]]], copy: "host flickers" },
      { block: "note", spans: [t("Only macOS was affected.")] },
    ],
  },
} as Partial<AnswerScreen>)

beforeAll(async () => {
  mockHost()
  const root = document.createElement("div")
  root.id = "root"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

async function looksIn(scheme: Scheme): Promise<Record<string, Look>> {
  return onDesktop(scheme, async () => {
    const seen: Record<string, Look> = {}
    const shown = async (s: AnswerScreen, name: string) => {
      tell({ kind: "screen", value: s })
      await frame()
      await frame()
      seen[name] = await looksAtRest(PARTS)
    }
    await shown(screen({ ...FINISHED, drawn: ++n }), "finished")
    await shown(screen({ face: { kind: "streaming", id: "m1", text: "A terminal", blocks: [{ block: "para", spans: [t("A terminal")] }] } } as Partial<AnswerScreen>), "streaming")
    await shown(screen({ working: "Reading", reply: null }), "working")
    await shown(screen({ face: { kind: "plain", text: "raw\noutput" } } as Partial<AnswerScreen>), "plain")
    await shown(screen({ heading: null, face: { kind: "message", text: "A message, as it was said." } } as Partial<AnswerScreen>), "message")
    tell({ kind: "openField", value: "" })
    await frame()
    seen.field = await looksAtRest(PARTS)
    tell({ kind: "closeField" })
    await frame()
    return seen
  })
}

test.runIf(server.browser === "chromium")("the answer card draws as its committed look, on both desktops", async () => {
  const all = { light: await looksIn("light"), dark: await looksIn("dark") }
  await expect(`${JSON.stringify(all, null, 2)}\n`).toMatchFileSnapshot("./__looks__/answer.chromium.json")
})
