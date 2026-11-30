// What the sessions panel's page tests share: drawing a panel and waiting
// for it to come to rest, and the rows and panels they draw.
import { expect } from "vitest"
import type { SessionsPanel } from "@/bindings"
import { tell } from "./host"

export type Row = SessionsPanel["rows"][number]

/** Whether the panel is still moving, or still closing over a conversation. */
export const moving = () => document.querySelector("[data-stage][data-moving], [data-stage][data-closing]") !== null

/** Draws a panel and waits for it to come to rest, as a person would see it. */
export const draw = async (panel: SessionsPanel) => {
  tell({ kind: "panel", value: panel })
  await expect.poll(moving, { message: "the panel never came to rest", timeout: 3000 }).toBe(false)
}

/** A listed session, quiet unless `over` says otherwise. */
export const session = (id: string, over: Partial<Row> = {}): Row => ({
  id,
  title: id === "s1" ? "the first" : "/work/two",
  cwd: null,
  at: null,
  open: false,
  current: false,
  reply: null,
  running: null,
  mark: null,
  ...over,
})

/** A listed panel over `rows`, with nothing asked, refused or open. */
export const listedOver = (rows: Row[], over: Partial<SessionsPanel> = {}): SessionsPanel => ({
  listing: { state: "listed", more: false },
  rows,
  asking: false,
  refused: null,
  conversation: null,
  peeking: false,
  ...over,
})
