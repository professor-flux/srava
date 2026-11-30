import { expect, test } from "vitest"
import type { AnswerScreen } from "@/bindings"
import { type Reading, reading, sameReading } from "./reading"

const at = (reply: number | null, kind: string, id: string | null = null): Reading => ({ reply, kind, id })

test("a screen's reading is its reply, its face's kind, and the message it shows", () => {
  const streaming = { heading: null, reply: 3, face: { kind: "streaming", id: "m1", text: "" }, working: null, drawn: 1 }
  expect(reading(streaming as AnswerScreen)).toEqual(at(3, "streaming", "m1"))
  expect(reading({ heading: null, reply: null, face: { kind: "nothing" }, working: null, drawn: 1 })).toEqual(at(null, "nothing"))
})

test("the same message keeps the place; another message, kind or reply does not", () => {
  expect(sameReading(null, at(1, "streaming", "m1"))).toBe(false)
  expect(sameReading(at(1, "streaming", "m1"), at(1, "streaming", "m1"))).toBe(true)
  expect(sameReading(at(1, "streaming", "m1"), at(1, "streaming", "m2"))).toBe(false)
  expect(sameReading(at(1, "streaming", "m1"), at(2, "streaming", "m1"))).toBe(false)
  expect(sameReading(at(1, "message"), at(1, "plain"))).toBe(false)
})

test("a finished reply keeps the place of the streamed one it became, and of itself, in the same reply only", () => {
  expect(sameReading(at(7, "streaming", "m9"), at(7, "finished"))).toBe(true)
  expect(sameReading(at(7, "finished"), at(7, "finished"))).toBe(true)
  expect(sameReading(at(7, "message"), at(7, "finished"))).toBe(false)
  expect(sameReading(at(7, "finished"), at(8, "finished"))).toBe(false)
})
