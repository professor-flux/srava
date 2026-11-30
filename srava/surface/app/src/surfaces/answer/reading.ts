// Whether a redraw shows what the reader was already reading, so their
// place is kept: the same message, or — in the same prompt's reply — the
// finished reply the streamed one became (surface/docs/conventions.md,
// Pages). Which reply is on the card is Rust's to say (`reply`).
import type { AnswerScreen } from "@/bindings"

export type Reading = { reply: number | null; kind: string; id: string | null }

export function reading(screen: AnswerScreen): Reading {
  const face = screen.face as { kind: string; id?: string }
  return { reply: screen.reply ?? null, kind: face.kind, id: face.id ?? null }
}

export function sameReading(was: Reading | null, now: Reading) {
  if (!was || was.reply !== now.reply) return false
  if (now.kind === "finished") return was.kind === "streaming" || was.kind === "finished"
  return was.kind === now.kind && was.id === now.id
}
