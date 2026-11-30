// The sessions panel's look, pinned: each part's computed style in every
// state it is drawn in, on both desktops, against a file committed when the
// look was last meant to change (surface/docs/design.md). A change that
// only moves where a class is written leaves the file as it was.
// Chromium's numbers: WebKit, which CI runs, cannot launch where the file
// is written, so it skips this.
import { beforeAll, expect, test } from "vitest"
import { server, userEvent } from "vitest/browser"
import type { SessionsPanel } from "@/bindings"
import { ms } from "@/design/token"
import { mockHost } from "@/test/host"
import { type Look, looksAtRest } from "@/test/looks"
import { onDesktop, type Scheme } from "@/test/scheme"
import { draw, listedOver, type Row, session } from "@/test/sessions"
import { start } from "./wire"

type Conversation = NonNullable<SessionsPanel["conversation"]>

const PARTS = {
  card: "#card",
  handle: "[data-handle]",
  "handle icon": "[data-handle] svg",
  stage: "[data-stage]",
  panel: "[data-panel]",
  rail: "[data-rail]",
  "rail items": "[data-rail] span",
  "rail images": "[data-rail] img",
  column: "[data-list-column]",
  header: "[data-header]",
  "header words": "[data-header] p",
  asking: "[data-asking]",
  search: "[data-search]",
  "search icon": "[data-search] svg",
  new: "[data-new]",
  "new icon": "[data-new] svg",
  refused: "[data-refused]",
  list: "[data-list]",
  rule: "[data-list] > [aria-hidden]",
  "rule line": "[data-list] > [aria-hidden] > div",
  row: "[data-session]",
  "row columns": "[data-session] > div",
  "row when": "[data-updated]",
  "row title": "[data-session] [data-title]",
  "row running": "[data-session] [data-running]",
  "row running words": "[data-session] [data-running] span",
  "row mark": "[data-session] [data-mark]",
  note: "[data-list-column] [data-empty], [data-unasked]",
  more: "[data-more]",
  close: "[data-close]",
  "close icon": "[data-close] svg",
  conversation: "[data-conversation]",
  "pane header": "[data-conversation] > div:first-child > div",
  "pane title": "[data-conversation] [data-title]",
  "agent title": "[data-agent-title]",
  unview: "[data-unview]",
  body: "[data-body]",
  exchange: "[data-exchange]",
  "asked column": "[data-exchange] > div:first-child",
  asked: "[data-asked]",
  "asked mark": "[data-exchange] [data-mark]",
  answered: "[data-answered]",
  steps: "[data-steps]",
  "steps trigger": "[data-steps] > button",
  "steps parts": "[data-steps] > button > *",
  "steps content": "[data-steps] > [data-slot=collapsible-content]",
  running: "[data-answered] [data-running]",
  thinking: "[data-thinking]",
  tool: "[data-tool]",
  plain: "[data-plain]",
  reply: "[data-answered] [data-face]",
  "reply blocks": "[data-answered] [data-face] > *",
  "reply items": "[data-answered] [data-face] li",
  "reply code": "[data-answered] [data-face] code",
  "reply cells": "[data-answered] [data-face] th, [data-answered] [data-face] td",
  copy: "[data-answered] [data-copy]",
  stopped: "[data-stopped]",
  composer: "[data-conversation] > div:last-child > div",
  chat: "[data-chat]",
  attach: "[data-attach]",
  send: "[data-send]",
}

const mark = "data:image/png;base64,iVBORw0KGgo="
const t = (text: string) => ({ span: "text" as const, text })
const row = (id: string, over: Partial<Row> = {}): Row => session(id, { title: `session ${id}`, ...over })
const ROWS = [
  row("s1", { at: { kind: "words", text: "yesterday" }, open: true, current: true }),
  row("s2", { running: "Reading the screen" }),
  row("s3", { mark, title: "a title long enough to wrap onto a second line and then be clamped at the end of it" }),
]
const listed = (over: Partial<SessionsPanel> = {}): SessionsPanel => listedOver(ROWS, { listing: { state: "listed", more: true }, ...over })
const CONVERSATION: Conversation = {
  id: "s1",
  title: "what is this image",
  agentTitle: "Image question",
  standing: "open",
  placeholder: "Write to this session",
  note: null,
  exchanges: [
    {
      asked: "what is this image",
      mark,
      blocks: [
        { block: "para", spans: [t("It is a city, "), { span: "strong", text: "at night" }, t(".")] },
        { block: "heading", spans: [t("Where")] },
        { block: "list", ordered: false, items: [[t("a river")], [t("a bridge "), { span: "code", text: "b1" }]] },
        { block: "code", text: "look(at)", copy: "look(at)" },
        { block: "table", header: [[t("part")], [t("seen")]], rows: [[[t("river")], [t("yes")]]], copy: "part seen" },
        { block: "note", spans: [t("Taken from the screenshot.")] },
      ],
      steps: "2 steps",
      thinking: "Looking at the lights.",
      tools: [
        { id: "t1", title: "Read the screenshot", badge: "read", status: "completed" },
        { id: "t2", title: "Search the web", badge: null, status: "failed" },
      ],
      plain: ["raw output"],
      state: { state: "done" },
    },
    {
      asked: "and the river?",
      mark: null,
      blocks: [{ block: "para", spans: [t("It runs")] }],
      steps: "Reading",
      thinking: null,
      tools: [],
      plain: [],
      state: { state: "running" },
    },
    { asked: "", mark: null, blocks: [], steps: null, thinking: null, tools: [], plain: [], state: { state: "stopped", why: "Stopped by you." } },
  ],
}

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
    await draw(listed({ peeking: true }))
    seen.peeking = await looksAtRest(PARTS)
    await draw(listed({ asking: true, refused: "That session is gone." }))
    seen.list = await looksAtRest(PARTS)
    const resting = document.querySelector<HTMLElement>('[data-session][data-current="false"]') as HTMLElement
    await userEvent.hover(resting)
    await new Promise((done) => setTimeout(done, ms("--row-fade") * 2))
    seen["pointed row"] = await looksAtRest({ row: "[data-session]" })
    await userEvent.unhover(resting)
    await draw(listed({ rows: [], listing: { state: "listed", more: false } }))
    seen.empty = await looksAtRest(PARTS)
    await draw(listed({ conversation: CONVERSATION }))
    await userEvent.click(document.querySelector("[data-steps] > button:not([data-running])") as HTMLElement)
    await expect.poll(() => document.querySelector("[data-tool]")).not.toBeNull()
    seen.conversation = await looksAtRest(PARTS)
    await draw(listed())
    return seen
  })
}

test.runIf(server.browser === "chromium")("the sessions panel draws as its committed look, on both desktops", async () => {
  const all = { light: await looksIn("light"), dark: await looksIn("dark") }
  await expect(`${JSON.stringify(all, null, 2)}\n`).toMatchFileSnapshot("./__looks__/sessions.chromium.json")
})
