import { expect, test } from "vitest"
import "./tokens.css"
import { ms, px } from "./token"

test("px and ms read the token's number, in its own unit", () => {
  expect(px("--tool-slide")).toBe(6)
  expect(ms("--tool-enter")).toBe(180)
})

// A token declared in the wrong unit — `0.18s` where `180ms` was meant —
// must fail loudly, not silently read as a number a thousand times too
// small: `ms("--tool-enter") / 1000` would turn `0.18s` into `0.00018s`.
test("px refuses a token that is not in px", () => {
  expect(() => px("--tool-enter")).toThrow()
})

test("ms refuses a token that is not in ms", () => {
  expect(() => ms("--tool-slide")).toThrow()
})
