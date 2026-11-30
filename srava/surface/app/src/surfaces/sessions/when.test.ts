import { expect, test } from "vitest"
import { when } from "./when"

const now = new Date(2026, 8, 26, 12, 0, 0)
const at = (y: number, mo: number, d: number, h: number, mi: number, s = 0) => new Date(y, mo, d, h, mi, s).toISOString()

test("the last minute reads as just now, the last hour in minutes", () => {
  expect(when(at(2026, 8, 26, 11, 59, 55), now)).toBe("Just now")
  expect(when(at(2026, 8, 26, 11, 42), now)).toBe("18 mins ago")
  expect(when(at(2026, 8, 26, 11, 59), now)).toBe("1 min ago")
})

test("older reads as the day, then the time", () => {
  expect(when(at(2026, 8, 26, 9, 30), now)).toMatch(/^Today · 9:30/)
  expect(when(at(2026, 8, 25, 12, 0), now)).toMatch(/^Yesterday · 12:00/)
  expect(when(at(2026, 7, 20, 2, 0), now)).toMatch(/^(20 Aug|Aug 20) · 2:00/)
})

test("a time that does not read as a date is shown as the agent spelled it", () => {
  expect(when("last tuesday-ish", now)).toBe("last tuesday-ish")
})
