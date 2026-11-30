import { beforeAll, expect, test } from "vitest"
import { userEvent } from "vitest/browser"
import type { ConsentCard } from "@/bindings"
import { frame, mockHost, type Posted, tell } from "@/test/host"
import { start } from "./wire"

let posted: Posted[]
const quiet = (p: Posted) => p.said.kind === "measured" || p.said.kind === "drawn"
const draw = async (card: ConsentCard) => tell({ kind: "card", value: card })
const buttons = () => [...document.querySelectorAll<HTMLButtonElement>("[data-choice]")]
const escape = (repeat = false) => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", repeat }))
// Every draw is its own send, as a real host's would be: a fresh number each
// call, unless a test names its own to test the numbering itself. `last`
// tracks the card most recently drawn, for a test that reads it back without
// drawing again.
let nextDraw = 1
let last: ConsentCard
const ask = (over: Partial<ConsentCard> = {}): ConsentCard => {
  last = {
    answers: "agent",
    draw: nextDraw++,
    id: "r1",
    session: "s1",
    heading: "Srava needs permission",
    subject: { kind: "command", text: "rm -rf build/" },
    explanation: null,
    declines: "no",
    choices: [
      { id: "once", label: "Allow once", primary: true },
      { id: "always", label: "Allow always", primary: false },
      { id: "no", label: "Reject", primary: false },
      { id: "never", label: "Reject always", primary: false },
    ],
    ...over,
  } as ConsentCard
  return last
}

beforeAll(async () => {
  posted = mockHost()
  const root = document.createElement("div")
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

test("a kind that is not the consent card's changes nothing", async () => {
  await draw(ask())
  tell({ kind: "screen", value: { heading: "not mine" } })
  tell({ kind: "frame" })
  expect(buttons()).toHaveLength(4)
  expect(document.body.textContent).not.toContain("not mine")
})

test("every option, in order, primary where told, sharing the width", async () => {
  await draw(ask())
  const b = buttons()
  expect(b).toHaveLength(4)
  expect(b.map((x) => x.textContent).join("|")).toBe("Allow once|Allow always|Reject|Reject always")
  expect(b[0]?.dataset.primary).toBe("true")
  expect(b.slice(1).some((x) => x.dataset.primary === "true")).toBe(false)
  expect(Math.abs((b[0]?.getBoundingClientRect().width ?? 0) - (b[3]?.getBoundingClientRect().width ?? 1))).toBeLessThan(1)
})

// shadcn's small button, `h-8`: eight of the design system's 4px.
test("a button is shadcn's small button, 32px tall", () => {
  expect(Math.round(buttons()[0]?.getBoundingClientRect().height ?? 0)).toBe(32)
})

test("a click reports exactly its ids, once; every button dies at the first", async () => {
  posted.length = 0
  const b = buttons()
  b[2]?.click()
  b[0]?.click()
  const chose = posted.filter((p) => p.said.kind === "chose").map((p) => p.said)
  expect(chose).toEqual([{ kind: "chose", draw: last.draw, id: "r1", option: "no" }])
  expect(b.every((x) => x.disabled)).toBe(true)
})

test("Escape presses the declining option, once", async () => {
  posted.length = 0
  await draw(ask())
  escape()
  escape()
  const chose = posted.filter((p) => p.said.kind === "chose")
  expect(chose.map((p) => p.said.option)).toEqual(["no"])
  expect(buttons().every((x) => x.disabled)).toBe(true)
})

test("with nothing to decline, Escape answers nothing", async () => {
  posted.length = 0
  await draw(ask({ declines: null }))
  escape()
  expect(posted.every(quiet)).toBe(true)
})

test("a held Escape repeating answers nothing", async () => {
  posted.length = 0
  await draw(ask())
  escape(true)
  expect(posted.every(quiet)).toBe(true)
  expect(buttons().every((x) => !x.disabled)).toBe(true)
})

test("drawn and chose carry the card's own draw number, so a click can be checked against the report for that exact send", async () => {
  posted.length = 0
  await draw(ask({ id: "r9" }))
  const sent = last.draw
  const drawn = posted.find((p) => p.said.kind === "drawn")
  expect(drawn?.said).toMatchObject({ draw: sent })
  buttons()[0]?.click()
  const chose = posted.find((p) => p.said.kind === "chose")
  expect(chose?.said).toMatchObject({ draw: sent, id: "r9", option: "once" })
})

test("a draw says drawn, once, before any press; a press at once still reaches the host", async () => {
  posted.length = 0
  await draw(ask({ id: "r2" }))
  expect(posted.filter((p) => p.said.kind === "drawn")).toHaveLength(1)
  expect(posted[0]?.said.kind).toBe("drawn")
  buttons()[0]?.click()
  expect(posted.some((p) => p.said.kind === "chose" && p.said.id === "r2" && p.said.option === "once")).toBe(true)
})

test("the card drawn again after a refused press is answerable", async () => {
  await draw(ask({ id: "r2" }))
  expect(buttons().every((x) => !x.disabled)).toBe(true)
})

test("an id comes back as the value it came as: number, string, null", async () => {
  for (const id of [5, "5", null]) {
    posted.length = 0
    await draw(ask({ id } as Partial<ConsentCard>))
    buttons()[0]?.click()
    const chose = posted.find((p) => p.said.kind === "chose")
    expect(chose?.said).toEqual({ kind: "chose", draw: last.draw, id, option: "once" })
  }
})

test("the size is posted at once, and rendering answers nothing", async () => {
  posted.length = 0
  await draw(ask())
  expect(posted.some((p) => p.said.kind === "measured")).toBe(true)
  expect(posted.every(quiet)).toBe(true)
})

test("a long command: whole, scrolling at the ceiling, from its first line, monospaced", async () => {
  const long = `echo start && ${Array.from({ length: 60 }, (_, i) => `step${i}`).join(" && ")} 2>/dev/null || true`
  await draw(ask({ subject: { kind: "command", text: long } }))
  await frame()
  const command = document.querySelector<HTMLElement>("[data-command]")
  expect(command?.textContent).toBe(long)
  // `max-h-24`: the command stops growing at 96px and scrolls.
  const ceiling = 96
  expect((command?.scrollHeight ?? 0) > (command?.clientHeight ?? 0)).toBe(true)
  expect(Math.round(command?.getBoundingClientRect().height ?? 0)).toBeLessThanOrEqual(ceiling)
  expect(command?.scrollTop).toBe(0)
  expect(getComputedStyle(command as Element).fontFamily).toContain("monospace")
})

test("the explanation: absent when null, clamped to three lines", async () => {
  expect(document.getElementById("explanation")?.hidden).toBe(true)
  await draw(ask({ explanation: "one" }))
  await frame()
  const line = document.getElementById("explanation")?.getBoundingClientRect().height ?? 0
  await draw(ask({ explanation: "one two three ".repeat(80) }))
  await frame()
  expect(document.getElementById("explanation")?.getBoundingClientRect().height ?? 0).toBeLessThanOrEqual(line * 3 + 1)
})

test("a grant card: prose subject, posts grant echoing which grant, not chose", async () => {
  posted.length = 0
  await draw({
    answers: "srava",
    draw: nextDraw++,
    grant: "chord",
    session: null,
    heading: "Srava needs a macOS permission",
    subject: { kind: "permission", text: "Screen Recording" },
    explanation: "why",
    choices: [
      { id: "open", label: "Open Settings", primary: true },
      { id: "later", label: "Not now", primary: false },
    ],
    declines: "later",
  } as ConsentCard)
  expect(document.querySelector("[data-permission]")).not.toBeNull()
  expect(document.querySelector("[data-command]")).toBeNull()
  buttons()[0]?.click()
  expect(posted.some((p) => p.said.kind === "grant" && p.said.grant === "chord" && p.said.option === "open")).toBe(true)
  expect(posted.some((p) => p.said.kind === "chose")).toBe(false)
})

test("a question names the session that asks it; srava's own card names none", async () => {
  await draw(ask({ session: "s2" }))
  expect(document.querySelector("[data-session]")?.textContent).toContain("s2")
  await draw({ ...ask(), answers: "srava", grant: "capture", session: null } as unknown as ConsentCard)
  expect(document.querySelector("[data-session]")).toBeNull()
})

test("agent text is text", async () => {
  const hostile = "<" + "img src=x onerror=alert(1)>"
  await draw(ask({ subject: { kind: "command", text: hostile } }))
  const command = document.querySelector("[data-command]")
  expect(command?.querySelector("img")).toBeNull()
  expect(command?.textContent).toBe(hostile)
})

test("the card posts both dimensions at its token width; unchanged posts once per draw", async () => {
  posted.length = 0
  await draw(ask())
  await frame()
  const m = posted.filter((p) => p.said.kind === "measured").at(-1)?.said
  const width = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--consent-width"))
  expect(Math.round(m?.width as number)).toBe(width)
  expect(m?.height as number).toBeGreaterThan(0)
  posted.length = 0
  await draw(ask())
  await frame()
  await document.fonts.ready
  await frame()
  expect(posted.filter((p) => p.said.kind === "measured")).toHaveLength(1)
  posted.length = 0
  await draw(ask())
  expect(posted.filter((p) => p.said.kind === "measured")).toHaveLength(1)
})

// The material behind the page is the card's only edge (appkit.rs rounds it
// to --card-corner). An outline of the page's own, at a tighter radius, shows
// as a dark arc outside the material at every corner.
test("the card draws no edge of its own", () => {
  const card = getComputedStyle(document.querySelector("#card") as Element)
  // Tailwind composes its shadows into one list; each must draw nothing.
  const lengths = card.boxShadow.match(/-?[\d.]+px/g) ?? []
  expect(lengths.every((l) => Number.parseFloat(l) === 0)).toBe(true)
  expect(card.borderTopLeftRadius).toBe("0px")
})

test("Tab then Enter or Space meant for another app presses nothing", async () => {
  await draw(ask())
  posted.length = 0
  await userEvent.keyboard("{Tab}{Enter}")
  await userEvent.keyboard("{Tab} ")
  expect(posted.filter((p) => p.said.kind === "chose")).toEqual([])
})
