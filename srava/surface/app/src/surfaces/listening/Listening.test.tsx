import { beforeAll, expect, test } from "vitest"
import type { ListeningFrame } from "@/bindings"
import { frame, mockHost, type Posted, tell } from "@/test/host"
import { start } from "./wire"

let posted: Posted[]
const draw = async (f: ListeningFrame) => tell({ kind: "frame", value: f })
const spans = () => posted.filter((p) => p.said.kind === "span").map((p) => p.said)
const line = () => document.getElementById("line") as HTMLElement

beforeAll(async () => {
  posted = mockHost()
  const root = document.createElement("div")
  // The window is sized by the host; one line tall, at the panel's floor.
  root.style.cssText = "width:240px;height:40px;position:relative"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

test("a kind that is not the listening panel's changes nothing", async () => {
  await draw({ line: "before", bars: [3, 3, 3], open: true })
  tell({ kind: "card", value: { heading: "not mine" } })
  expect(line().textContent).toBe("before")
})

test("the line is drawn, and its natural width reported", async () => {
  await draw({ line: "Srava is listening.", bars: [3, 3, 18], open: true })
  await frame()
  expect(line().textContent).toBe("Srava is listening.")
  expect(spans().at(-1)?.line as number).toBeGreaterThan(0)
})

test("a bar takes the height it is given, and there are three of them", async () => {
  const bars = document.querySelectorAll("#wave > i")
  expect(bars).toHaveLength(3)
  // The height it was given is on the element at once; the height it is
  // drawn at travels there over `--wave-tick * 0.8`, which is what makes a
  // new report a movement rather than a jump. So the asked-for height is
  // asserted directly, and the drawn one polled until the transition has
  // run, rather than after a fixed wait that is either flaky or slow.
  expect((bars[2] as HTMLElement).style.height).toBe("18px")
  await expect.poll(() => getComputedStyle(bars[2] as Element).height).toBe("18px")
})

test("a truncated line is cut, never marked with an ellipsis", async () => {
  // On a line that runs right to left, `text-overflow: ellipsis` puts its
  // "…" at the *start* — three dots in front of what a person just said.
  const long = "a sentence far too long to fit inside the panel it is drawn in"
  await draw({ line: long, bars: [3, 3, 3], open: true })
  expect(getComputedStyle(line()).textOverflow).toBe("clip")
  expect(line().textContent?.startsWith("…")).toBe(false)
})

test("the width is posted at once (a hidden window runs no frames)", async () => {
  posted.length = 0
  await draw({ line: "Srava is listening.", bars: [3, 3, 18], open: true })
  expect(spans().length).toBeGreaterThan(0)
})

test("the words replace the line rather than joining it below", async () => {
  await draw({ line: "Hey, can you do a basic user research", bars: [3, 3, 3], open: true })
  expect(line().textContent).toBe("Hey, can you do a basic user research")
  expect(document.querySelectorAll("#hud p")).toHaveLength(1)
})

test("the panel is one line tall whatever it says", async () => {
  const tall = document.getElementById("hud")?.getBoundingClientRect().height
  await draw({ line: "a much longer sentence than the one before it", bars: [3, 3, 3], open: true })
  await frame()
  expect(document.getElementById("hud")?.getBoundingClientRect().height).toBe(tall)
})

test("long words: whole, at their natural width, truncated from the head", async () => {
  posted.length = 0
  const long = "the beginning of a long sentence that ends with the part still being said"
  await draw({ line: long, bars: [3, 3, 3], open: true })
  await frame()
  expect(line().textContent).toBe(long)
  expect(spans().at(-1)?.line as number).toBeGreaterThan(line().clientWidth)
  expect(getComputedStyle(line()).direction).toBe("rtl")
  expect(getComputedStyle(line().firstElementChild as Element).direction).toBe("ltr")
})

// The bars move their height alone, on CSS's own `ease-out`; the line runs
// right to left by style alone, its words embedded left to right in it.
test("a bar eases its height alone, and the line's direction is style, not markup", async () => {
  await draw({ line: "Srava is listening.", bars: [3, 9, 6], open: true })
  const bar = getComputedStyle(document.querySelector("#wave > i") as Element)
  expect(bar.transitionProperty).toBe("height")
  expect(bar.transitionTimingFunction).toBe("ease-out")
  expect(line().hasAttribute("dir")).toBe(false)
  expect(getComputedStyle(line()).direction).toBe("rtl")
  expect(getComputedStyle(line().firstElementChild as Element).unicodeBidi).toBe("embed")
})

test("heard: the line is what was heard, and the bars stop moving", async () => {
  await draw({ line: "what is this", bars: [3, 3, 3], open: false })
  expect(line().textContent).toBe("what is this")
  expect(getComputedStyle(document.querySelector("#wave > i") as Element).transitionProperty).toBe("none")
})

test("a person's words are text, never markup", async () => {
  const hostile = "<" + "img src=x onerror=alert(1)>"
  await draw({ line: hostile, bars: [3, 3, 3], open: true })
  expect(line().querySelector("img")).toBeNull()
  expect(line().textContent).toBe(hostile)
})
