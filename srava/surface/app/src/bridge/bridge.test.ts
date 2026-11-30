import { expect, test } from "vitest"
import { commands } from "@/bindings"
import { mockHost, saidOf, tell } from "@/test/host"
import { receive } from "./receive"
import { speaker } from "./say"

test("posts are numbered from one, per surface", async () => {
  const posted = mockHost()
  const say = speaker(commands.listening)
  say({ kind: "ready" })
  say({ kind: "span", line: 1 })
  await Promise.resolve()
  expect(posted.map((p) => [p.cmd, p.seq])).toEqual([
    ["listening", 1],
    ["listening", 2],
  ])
})

test("what the host tells reaches the surface's route; what is not a told value does not", () => {
  const got: unknown[] = []
  receive<{ kind: string }>((told) => got.push(told))
  tell({ kind: "frame", value: { heading: "h" } })
  window.__srava?.receive(null)
  window.__srava?.receive("frame")
  window.__srava?.receive({ value: 1 })
  expect(got).toEqual([{ kind: "frame", value: { heading: "h" } }])
})

test("the bridge is the page's own: frozen, and not replaceable", () => {
  receive(() => {})
  const bridge = window.__srava
  expect(Object.isFrozen(bridge)).toBe(true)
  expect(() => {
    ;(window as unknown as { __srava: unknown }).__srava = { receive: () => {} }
  }).toThrow(TypeError)
  expect(window.__srava).toBe(bridge)
})

test("a refused post is logged, not thrown", async () => {
  const posted = mockHost()
  const say = speaker(async () => {
    throw new Error("refused")
  })
  expect(() => say({ kind: "ready" })).not.toThrow()
  expect(saidOf(posted)).toEqual([])
})
