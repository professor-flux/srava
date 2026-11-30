import { beforeAll, expect, test } from "vitest"
import { mockHost, type Posted, tell } from "@/test/host"
import { start } from "./wire"

let posted: Posted[]
const trails = () => document.querySelectorAll("#ink path.trail")
const point = (x: number, y: number) => tell({ kind: "point", value: { x, y } })

beforeAll(async () => {
  posted = mockHost()
  document.documentElement.style.cssText = "width:800px;height:600px"
  const root = document.createElement("div")
  root.style.cssText = "position:fixed;inset:0;width:800px;height:600px"
  document.body.append(root)
  await start(root)
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

test("a kind that is not the overlay's changes nothing", () => {
  tell({ kind: "watch" })
  tell({ kind: "screen", value: { heading: "not mine" } })
  tell({ kind: "openField", value: "" })
  expect(trails()).toHaveLength(0)
})

/**
 * The sheet takes no pointer event, so a drag over it must produce
 * nothing at all — no trail, and nothing posted back. This is the whole
 * promise of the surface, and the only place a regression would show before
 * a person met it as a click that did not land.
 */
test("a_drag_over_the_sheet_is_neither_drawn_nor_reported", () => {
  const before = posted.length
  for (const type of ["pointerdown", "pointermove", "pointerup"]) {
    window.dispatchEvent(new PointerEvent(type, { clientX: 100, clientY: 200, bubbles: true }))
  }
  expect(trails(), "the page drew something it was never told").toHaveLength(0)
  expect(posted.length, "the page reported a drawing of its own").toBe(before)
})

/** In the layout: nothing on this page may receive a pointer. */
test("nothing_on_the_sheet_receives_the_pointer", () => {
  for (const node of [document.body, document.getElementById("ink") as Element]) {
    expect(getComputedStyle(node).pointerEvents, `${node.nodeName} takes the pointer`).toBe("none")
  }
})

test("the trail follows the positions the host watched", () => {
  tell({ kind: "watch" })
  // The first point has nothing to be joined to; each one after it draws a
  // segment back to the one before.
  point(100, 200)
  expect(trails()).toHaveLength(0)
  point(300, 250)
  point(500, 300)
  expect(trails()).toHaveLength(2)

  const first = trails()[0] as SVGPathElement
  expect(first.getAttribute("d")).toBe("M100 200 L300 250")
})

test("a lift starts a new line rather than joining the last point", () => {
  tell({ kind: "watch" })
  point(10, 10)
  point(20, 20)
  tell({ kind: "lift" })
  point(300, 300)
  expect(trails(), "the next stroke was joined to the last").toHaveLength(1)
  point(310, 310)
  expect(trails()).toHaveLength(2)
  expect((trails()[1] as SVGPathElement).getAttribute("d")).toBe("M300 300 L310 310")
})

test("a new watching starts a new trail rather than joining the last one", () => {
  tell({ kind: "watch" })
  point(10, 10)
  expect(trails(), "the sheet kept the drawing from the gesture before").toHaveLength(0)
})

test("the trail is drawn one spacing unit wide, in a colour", () => {
  tell({ kind: "watch" })
  point(10, 10)
  point(40, 40)
  const trail = getComputedStyle(trails()[0] as Element)
  const unit = getComputedStyle(document.documentElement).getPropertyValue("--spacing").trim()
  expect(unit).not.toBe("")
  expect(trail.strokeWidth).toBe(unit)
  expect(trail.stroke).not.toBe("none")
  tell({ kind: "withdraw" })
})

test("the trail fades, and withdrawing clears the ink", async () => {
  tell({ kind: "watch" })
  point(10, 10)
  point(20, 20)
  expect(trails()).toHaveLength(1)

  // Past `--trail-ms`: the segment removes itself on `animationend`.
  const trail = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--trail-ms"))
  await new Promise((done) => setTimeout(done, trail + 100))
  expect(trails()).toHaveLength(0)

  point(30, 30)
  point(40, 40)
  tell({ kind: "withdraw" })
  expect(document.querySelectorAll("#ink path")).toHaveLength(0)
})
