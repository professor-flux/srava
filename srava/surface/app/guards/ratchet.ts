// Files allowed to break a guard today, while the pages move onto the
// design system one at a time (spec §5). The list only shrinks: a new
// offender fails, and so does a listed file that has become clean.
import { readFileSync } from "node:fs"
import path from "node:path"
import { DESIGN } from "./source.ts"

export type Guard = "G2" | "G3" | "G4" | "G5"
type Ratchet = Partial<Record<Guard, string[]>>

const listed = (): Ratchet => JSON.parse(readFileSync(path.join(DESIGN, "ratchet.json"), "utf8")) as Ratchet

export function held(guard: Guard, violations: Map<string, string[]>, ratchet: Ratchet = listed()): string[] {
  const allowed = new Set(ratchet[guard] ?? [])
  const failures: string[] = []
  for (const [file, found] of violations) {
    if (!allowed.has(file)) failures.push(`${file} breaks ${guard}: ${found.join(", ")}`)
  }
  for (const file of allowed) {
    if (!violations.has(file)) failures.push(`${file} is clean: take it off ratchet.json ${guard}`)
  }
  return failures
}
