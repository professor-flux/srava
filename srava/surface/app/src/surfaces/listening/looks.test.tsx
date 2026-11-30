// The listening panel's look, pinned, as the sessions panel's is
// (sessions/looks.test.tsx): every part's computed style while hearing and
// once heard, on both desktops, against a committed file. Chromium's numbers:
// WebKit, which CI runs, cannot launch where the file is written, so it
// skips this.
import { beforeAll, expect, test } from "vitest"
import { server } from "vitest/browser"
import type { ListeningFrame } from "@/bindings"
import { frame, mockHost, tell } from "@/test/host"
import { type Look, looksAtRest } from "@/test/looks"
import { onDesktop, type Scheme } from "@/test/scheme"
import { start } from "./wire"

const PARTS = { hud: "#hud", wave: "#wave", bars: "#wave > *", line: "#line", words: "#line > span" }

beforeAll(async () => {
  mockHost()
  const root = document.createElement("div")
  root.style.cssText = "width:240px;height:40px;position:relative"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

async function looksIn(scheme: Scheme): Promise<Record<string, Look>> {
  return onDesktop(scheme, async () => {
    const seen: Record<string, Look> = {}
    const shown = async (f: ListeningFrame, name: string) => {
      tell({ kind: "frame", value: f })
      await frame()
      seen[name] = await looksAtRest(PARTS)
    }
    await shown({ line: "Srava is listening.", bars: [5, 12, 18], open: true }, "hearing")
    await shown(
      { line: "the beginning of a long sentence that ends with the part still being said", bars: [3, 9, 6], open: true },
      "long",
    )
    await shown({ line: "what is this", bars: [3, 3, 3], open: false }, "heard")
    return seen
  })
}

test.runIf(server.browser === "chromium")("the listening panel draws as its committed look, on both desktops", async () => {
  const all = { light: await looksIn("light"), dark: await looksIn("dark") }
  await expect(`${JSON.stringify(all, null, 2)}\n`).toMatchFileSnapshot("./__looks__/listening.chromium.json")
})
