import { beforeAll, expect, test, vi } from "vitest"
import type { AnswerScreen } from "@/bindings"
import { frame, mockHost, type Posted, tell } from "@/test/host"
import { onDesktop } from "@/test/scheme"
import { start } from "./wire"

let posted: Posted[]
const show = async (s: AnswerScreen) => tell({ kind: "screen", value: s })
const openField = async (text = "") => tell({ kind: "openField", value: text })
const closeField = async () => tell({ kind: "closeField" })
const body = () => document.getElementById("body") as HTMLElement
const heading = () => document.getElementById("heading") as HTMLElement
const para = (text: string) => [{ block: "para", spans: [{ span: "text", text }] }]
let n = 0
const next = () => ++n
const said = (text: string, id = "m1"): AnswerScreen =>
  ({ heading: "what is this", reply: null, face: { kind: "streaming", id, text, blocks: para(text) }, working: null, drawn: next() }) as AnswerScreen
const key = (repeat = false) => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", repeat }))
const token = (name: string) =>
  Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name))

beforeAll(async () => {
  posted = mockHost()
  const root = document.createElement("div")
  // As the page's own html names it, so its stylesheet reaches it.
  root.id = "root"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

/**
 * The card casts its own shadow, shadcn's `Card`'s, on every
 * host, into room the window holds for it beside and below.
 */
test("the card draws its own shadow, in room the window holds for it", async () => {
  await show(said("Done."))
  const card = getComputedStyle(document.getElementById("card") as Element)
  expect(card.boxShadow, "the card casts no shadow").not.toBe("none")
  const root = getComputedStyle(document.getElementById("root") as Element)
  const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  expect(root.paddingLeft).toBe(token("--shadow-side"))
  expect(root.paddingRight).toBe(token("--shadow-side"))
  expect(root.paddingBottom).toBe(token("--shadow-below"))
  expect(root.paddingTop, "the card hangs from the window's top").toBe("0px")
})

/**
 * The card paints its own panel; on Linux, where no material stands behind
 * the page, nothing is painted around it either.
 */
test("on Linux the window around the card stays clear", async () => {
  await show(said("Done."))
  document.documentElement.dataset.host = "linux"
  try {
    expect(getComputedStyle(document.body).backgroundColor, "the window paints a ground").toBe("rgba(0, 0, 0, 0)")
  } finally {
    delete document.documentElement.dataset.host
  }
})

test("a kind that is not the answer card's changes nothing", async () => {
  await show({ heading: "before", reply: null, face: { kind: "message", text: "Done." }, working: null, drawn: next() } as AnswerScreen)
  tell({ kind: "card", value: { heading: "not mine" } })
  tell({ kind: "offer", value: "data:," })
  expect(heading().textContent).toBe("before")
  expect(body().textContent).toContain("Done.")
})

test("the heading is the question, capped at its token's lines; none is none", async () => {
  await show({ heading: "a question", reply: null, face: { kind: "message", text: "Done." }, working: null, drawn: next() } as AnswerScreen)
  await frame()
  const line = heading().getBoundingClientRect().height
  await show({ heading: "a question ".repeat(60), reply: null, face: { kind: "message", text: "Done." }, working: null, drawn: next() } as AnswerScreen)
  await frame()
  expect(heading().getBoundingClientRect().height).toBeLessThanOrEqual(line * token("--answer-head-lines") + 1)
  await show({ heading: null, reply: null, face: { kind: "message", text: "Done." }, working: null, drawn: next() } as AnswerScreen)
  expect(heading().hidden).toBe(true)
})

test("a long answer: whole, capped, scrolling only when needed, from its first line", async () => {
  const long = "line of the answer\n".repeat(200)
  await show(said(long))
  await frame()
  expect(body().textContent).toBe(long)
  expect(Math.round(document.getElementById("card")?.getBoundingClientRect().height ?? 0)).toBeLessThanOrEqual(token("--answer-max-h"))
  expect(body().scrollHeight).toBeGreaterThan(body().clientHeight)
  expect(body().scrollTop).toBe(0)
  expect(getComputedStyle(body()).overflowY).toBe("auto")
})

test("the same message keeps the place; a new one starts at the top", async () => {
  const long = "line of the answer\n".repeat(200)
  body().scrollTop = 200
  await show(said(`${long}more\n`))
  expect(body().scrollTop).toBeGreaterThanOrEqual(199)
  await show(said(long, "m2"))
  expect(body().scrollTop).toBe(0)
})

test("a streamed reply that finishes keeps the place; another prompt's starts at the top", async () => {
  const long = "line of the answer\n".repeat(200)
  const blocks = Array.from({ length: 200 }, (_, i) => ({ block: "para", spans: [{ span: "text", text: `line ${i}` }] }))
  const finished = (reply: number) =>
    ({ heading: "what is this", reply, face: { kind: "finished", blocks }, working: null, drawn: next() }) as AnswerScreen
  await show({ heading: "what is this", reply: 7, face: { kind: "streaming", id: "m9", text: long, blocks: para(long) }, working: null, drawn: next() } as AnswerScreen)
  body().scrollTop = 200
  await show(finished(7))
  expect(body().scrollTop).toBeGreaterThanOrEqual(199)
  body().scrollTop = 200
  await show(finished(8))
  expect(body().scrollTop).toBe(0)
  body().scrollTop = 200
  await show(finished(8))
  expect(body().scrollTop).toBeGreaterThanOrEqual(199)
})

test("no auto-linking, and agent text is text", async () => {
  await show({ heading: null, reply: null, face: { kind: "finished", blocks: [{ block: "para", spans: [{ span: "text", text: "see https://example.com/x" }] }] }, working: null, drawn: next() } as AnswerScreen)
  expect(body().querySelector("a")).toBeNull()
  expect(body().textContent).toContain("https://example.com/x")
  const hostile = "<" + "script>alert(1)" + "</" + "script>"
  await show({ heading: hostile, reply: null, face: { kind: "plain", text: hostile }, working: null, drawn: next() } as AnswerScreen)
  expect(body().querySelector("script")).toBeNull()
  expect(heading().querySelector("script")).toBeNull()
})

test("every block kind, and one this build does not know", async () => {
  await show({
    heading: null,
    reply: null,
    face: {
      kind: "finished",
      blocks: [
        { block: "heading", spans: [{ span: "text", text: "H" }] },
        { block: "list", ordered: true, items: [[{ span: "text", text: "a" }], [{ span: "text", text: "b" }]] },
        { block: "code", text: "x\ny" },
        { block: "note", spans: [{ span: "text", text: "n" }] },
        { block: "table", header: [[], [{ span: "text", text: "Score" }]], rows: [[[{ span: "text", text: "India" }], [{ span: "text", text: "32/4" }]]] },
        { block: "surprise", text: "s" },
      ],
    },
    working: null,
    drawn: next(),
  } as unknown as AnswerScreen)
  expect(body().querySelector("ol")).not.toBeNull()
  expect(body().querySelectorAll("li")).toHaveLength(2)
  expect(body().querySelector("[data-block=code]")?.textContent).toContain("\n")
  expect(body().querySelectorAll("[data-block=table] th")).toHaveLength(2)
  expect(body().querySelector("[data-block=table] td")?.textContent).toBe("India")
  expect([...body().querySelectorAll("[data-block=para]")].some((p) => p.textContent?.includes("surprise"))).toBe(true)
  await show({ heading: null, reply: null, face: { kind: "a_kind_from_the_future" }, working: null, drawn: next() } as unknown as AnswerScreen)
  expect(body().querySelector("[data-face=plain]")).not.toBeNull()
  expect(body().textContent).toContain("future")
})

// What a copy takes, and whether a block has one, are Rust's: the
// button copies the string it was given, and a block given none has none.
test("a block offered for copying copies exactly that; one that is not has no button", async () => {
  const copied: string[] = []
  const spy = vi.spyOn(navigator.clipboard, "writeText").mockImplementation(async (text) => void copied.push(text))
  const cell = (text: string) => [{ span: "text", text }]
  const tsv = "Team\tScore\nIndia\t32/4\nJapan\t30/3"
  await show({
    heading: null,
    reply: null,
    face: {
      kind: "finished",
      blocks: [
        { block: "code", text: "s[::-1]", copy: "s[::-1]" },
        { block: "code", text: "only read", copy: null },
        { block: "table", header: [cell("Team"), cell("Score")], rows: [[cell("India"), cell("32/4")], [cell("Japan"), cell("30/3")]], copy: tsv },
      ],
    },
    working: null,
    drawn: next(),
  } as AnswerScreen)
  const buttons = [...body().querySelectorAll<HTMLButtonElement>("[data-copy]")]
  expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual(["Copy code", "Copy table"])
  buttons.forEach((b) => b.click())
  await vi.waitFor(() => expect(copied).toEqual(["s[::-1]", tsv]))
  await vi.waitFor(() => expect(buttons[0]?.getAttribute("aria-label")).toBe("Copied"))
  expect(body().querySelector("[data-block=code]")?.textContent).toBe("s[::-1]")
  spy.mockRestore()
})

test("while the agent works, one line: the turning mark and the word it was given, and no tool lines", async () => {
  await show({ heading: null, reply: null, face: { kind: "nothing" }, working: "Reading", drawn: next() } as AnswerScreen)
  const working = document.querySelectorAll<HTMLElement>("[data-working]")
  expect(working).toHaveLength(1)
  expect(working[0]?.textContent).toBe("Reading")
  expect(working[0]?.querySelector("[data-turning]"), "no turning mark").not.toBeNull()
  expect(document.querySelectorAll("[data-tool]")).toHaveLength(0)
  await show({ heading: null, reply: null, face: { kind: "streaming", id: "m1", text: "writing", blocks: para("writing") }, working: null, drawn: next() } as AnswerScreen)
  expect(document.querySelector("[data-face=reply]")).not.toBeNull()
  expect(document.querySelectorAll("[data-working]")).toHaveLength(0)
})

test("close and Escape each report a dismissal, and nothing else", () => {
  posted.length = 0
  document.getElementById("close")?.click()
  key()
  expect(posted.filter((p) => p.said.kind === "dismissed")).toHaveLength(2)
  expect(posted.every((p) => p.said.kind === "dismissed")).toBe(true)
})

test("a held Escape repeating dismisses nothing", () => {
  posted.length = 0
  key(true)
  expect(posted.some((p) => p.said.kind === "dismissed")).toBe(false)
})

test("the field: typed is the whole field; Escape in it gives up, not a dismissal", async () => {
  posted.length = 0
  await openField()
  const field = document.querySelector<HTMLInputElement>("[data-field]") as HTMLInputElement
  field.value = "what is"
  field.dispatchEvent(new Event("input", { bubbles: true }))
  field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))
  expect(posted.some((p) => p.said.kind === "typed" && p.said.text === "what is")).toBe(true)
  expect(posted.some((p) => p.said.kind === "gaveUp")).toBe(true)
  expect(posted.some((p) => p.said.kind === "dismissed")).toBe(false)
  await closeField()
})

test("the field opens holding what the host shows, and keeps the cursor when told what it already holds", async () => {
  await openField("why")
  const field = document.querySelector<HTMLInputElement>("[data-field]") as HTMLInputElement
  expect(field.value).toBe("why")
  field.value = "why is"
  field.dispatchEvent(new Event("input", { bubbles: true }))
  field.setSelectionRange(1, 1)
  await openField("why is")
  expect(field.value).toBe("why is")
  expect(field.selectionStart, "the cursor moved under the person's typing").toBe(1)
  await closeField()
})

test("the open field is cleared or filled when the host shows other text", async () => {
  await openField()
  const field = document.querySelector<HTMLInputElement>("[data-field]") as HTMLInputElement
  field.value = "stale"
  field.dispatchEvent(new Event("input", { bubbles: true }))
  await openField("")
  expect(field.value).toBe("")
  await openField("filled")
  expect(field.value).toBe("filled")
  await closeField()
})

// Enter is what sends a written gesture.
test("Enter sends the field as it stands; an input method's Enter and a held one do not", async () => {
  posted.length = 0
  await openField()
  const field = document.querySelector<HTMLInputElement>("[data-field]") as HTMLInputElement
  field.value = "what is this"
  const enter = (init: KeyboardEventInit, keyCode?: number) => {
    const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init })
    // Engines ignore `keyCode` in the init dictionary; WebKit reports 229
    // for the Enter that ends a composition, after the composition ended.
    if (keyCode !== undefined) Object.defineProperty(event, "keyCode", { value: keyCode })
    return field.dispatchEvent(event)
  }
  enter({ isComposing: true })
  enter({}, 229)
  enter({ repeat: true })
  expect(posted.some((p) => p.said.kind === "sent")).toBe(false)
  expect(enter({})).toBe(false) // default prevented
  expect(posted.filter((p) => p.said.kind === "sent").map((p) => p.said)).toEqual([
    { kind: "sent", text: "what is this" },
  ])
  expect(posted.some((p) => p.said.kind === "dismissed")).toBe(false)
  await closeField()
})

test("the field stands alone; the next render brings heading and the word back", async () => {
  const working = {
    heading: "what is this",
    reply: null,
    face: { kind: "nothing" },
    working: "Running",
  } as AnswerScreen
  await show({ ...working, drawn: next() })
  await openField()
  expect(heading().hidden).toBe(true)
  expect(document.querySelectorAll("[data-working]")).toHaveLength(0)
  await closeField()
  await show({ ...working, drawn: next() })
  expect(heading().hidden).toBe(false)
  expect(document.querySelectorAll("[data-working]")).toHaveLength(1)
})

test("the size is posted at once, at the token width; unchanged posts once per draw", async () => {
  posted.length = 0
  await show(said("at once"))
  expect(posted.some((p) => p.said.kind === "measured")).toBe(true)
  posted.length = 0
  await show(said("short"))
  await frame()
  const m = posted.filter((p) => p.said.kind === "measured").at(-1)?.said
  expect(Math.round(m?.width as number)).toBe(token("--answer-width"))
  expect(m?.height as number).toBeGreaterThan(0)
  posted.length = 0
  await show(said("short"))
  await frame()
  await document.fonts.ready
  await frame()
  expect(posted.filter((p) => p.said.kind === "measured")).toHaveLength(1)
  posted.length = 0
  await show(said("short"))
  expect(posted.filter((p) => p.said.kind === "measured")).toHaveLength(1)
})

test("spans are set as marked, a link shows where it goes and goes nowhere", async () => {
  const hostile = "<" + "script>alert(1)" + "</" + "script>"
  await show({
    heading: null,
    reply: null,
    face: {
      kind: "finished",
      blocks: [
        {
          block: "para",
          spans: [
            { span: "text", text: "India won by " },
            { span: "strong", text: "2 runs" },
            { span: "text", text: " " },
            { span: "emph", text: "just" },
            { span: "text", text: " " },
            { span: "code", text: hostile },
            { span: "text", text: " at " },
            { span: "link", text: "ESPN", url: "https://espn.in/x" },
            { span: "surprise", text: "?" },
          ],
        },
      ],
    },
    working: null,
    drawn: next(),
  } as unknown as AnswerScreen)
  expect(body().querySelector("strong")?.textContent).toBe("2 runs")
  expect(body().querySelector("em")?.textContent).toBe("just")
  expect(body().querySelector("code")?.textContent).toBe(hostile)
  expect(body().querySelector("script")).toBeNull()
  expect(body().querySelector("a")).toBeNull()
  expect(body().querySelector("[data-span=link]")?.textContent).toBe("ESPN (https://espn.in/x)")
  expect(body().textContent).toContain("surprise")
})

// No material stands behind this window (appkit.rs): the card paints its own
// ground, shadcn's `Card` in the design system's values.
test("the card paints its own rounded ground", async () => {
  await show(said("a reply"))
  const card = getComputedStyle(document.querySelector("#card") as Element)
  // `rounded-xl`: the design system's 10px.
  expect(card.borderTopLeftRadius).toBe("10px")
  // `--card` (neutral 25), in the light mode the card holds whatever the
  // desktop's.
  expect(card.backgroundColor).toBe("rgb(251, 250, 246)")
})

/**
 * The card is drawn in the light mode whatever the desktop's, shadcn's
 * `dark:` variants included: a dark desktop does not wash the open field
 * in the dark mode's grey.
 */
test("the open field is drawn in the card's light mode on a dark desktop", async () => {
  await openField()
  const group = () => getComputedStyle(document.querySelector("[data-slot=input-group]") as Element).backgroundColor
  const light = group()
  expect(await onDesktop("dark", group), "the field on a dark desktop").toBe(light)
  await closeField()
})

/** Expand hands the reply to its conversation; there is nothing to expand
 * before a reply, or on the field. */
test("expand is offered on a reply, and says so", async () => {
  await show({ heading: "q", reply: null, face: { kind: "nothing" }, working: "Reading", drawn: next() } as AnswerScreen)
  expect(document.querySelector("[data-expand]"), "expand with no reply").toBeNull()
  await show({ ...said("the answer"), reply: 4 } as AnswerScreen)
  const expand = document.querySelector<HTMLButtonElement>("[data-expand]")
  expect(expand, "no expand on a reply").not.toBeNull()
  posted.length = 0
  expand?.click()
  expect(posted.map((p) => p.said.kind)).toEqual(["expanded"])
})

// A reply is drawn in its finished shapes while it streams — the
// table is a table, the bold is bold, and no mark shows on the way.
test("a streaming reply is drawn as blocks, never as its marks", async () => {
  await show({
    heading: null,
    reply: 9,
    face: {
      kind: "streaming",
      id: "m1",
      text: "India won by **2 runs**\n\n| | Score |\n|---|---|\n| India | 32/4 |",
      blocks: [
        { block: "para", spans: [{ span: "text", text: "India won by " }, { span: "strong", text: "2 runs" }] },
        { block: "table", header: [[], [{ span: "text", text: "Score" }]], rows: [[[{ span: "text", text: "India" }], [{ span: "text", text: "32/4" }]]] },
      ],
    },
    working: null,
    drawn: next(),
  } as AnswerScreen)
  expect(body().querySelector("[data-face=reply] strong")?.textContent).toBe("2 runs")
  expect(body().querySelector("[data-face=reply] [data-block=table]")).not.toBeNull()
  expect(body().textContent).not.toContain("**")
  expect(body().textContent).not.toContain("|")
})

test("an older screen arriving after a newer one changes nothing", async () => {
  const older = { ...said("the streaming face"), drawn: next() } as AnswerScreen
  const newer = { ...said("the finished reply"), drawn: next() } as AnswerScreen
  await show(newer)
  await show(older)
  expect(body().textContent).toContain("the finished reply")
  expect(body().textContent).not.toContain("the streaming face")
})
