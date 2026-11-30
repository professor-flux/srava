// The consent card's look, pinned: every part's computed style for each kind
// of card it draws, on both desktops, against a committed file. Chromium's
// numbers: WebKit, which CI runs, cannot launch where the file is written,
// so it skips this.
import { beforeAll, expect, test } from "vitest"
import { server } from "vitest/browser"
import type { ConsentCard } from "@/bindings"
import { frame, mockHost, tell } from "@/test/host"
import { type Look, looksAtRest } from "@/test/looks"
import { onDesktop, type Scheme } from "@/test/scheme"
import { start } from "./wire"

const PARTS = {
  card: "#card",
  header: "#card [data-slot=card-header]",
  title: "#card [data-slot=card-title]",
  session: "[data-session]",
  content: "#card [data-slot=card-content]",
  command: "[data-command]",
  permission: "[data-permission]",
  explanation: "#explanation",
  footer: "#card [data-slot=card-footer]",
  choices: "[data-choice]",
  labels: "[data-choice] > span",
}

let draw = 1
const card = (over: Partial<ConsentCard>): ConsentCard =>
  ({
    answers: "agent",
    draw: draw++,
    id: "r1",
    session: "fix the build",
    heading: "Claude wants to run a command",
    subject: { kind: "command", text: "rm -rf build/" },
    explanation: null,
    declines: "no",
    choices: [
      { id: "once", label: "Allow once", primary: true },
      { id: "always", label: "Allow always", primary: false },
      { id: "no", label: "Reject", primary: false },
    ],
    ...over,
  }) as ConsentCard

beforeAll(async () => {
  mockHost()
  const root = document.createElement("div")
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

async function looksIn(scheme: Scheme): Promise<Record<string, Look>> {
  return onDesktop(scheme, async () => {
    const seen: Record<string, Look> = {}
    const shown = async (c: ConsentCard, name: string) => {
      tell({ kind: "card", value: c })
      await frame()
      seen[name] = await looksAtRest(PARTS)
    }
    await shown(card({}), "command")
    await shown(
      card({
        subject: { kind: "command", text: "npm publish\n".repeat(12) },
        explanation:
          "The agent wants to publish the branch it has been working on, and says why at some length so the explanation is clamped to the lines the card has room for.",
      }),
      "long command, explained",
    )
    await shown(card({ session: null, subject: { kind: "permission", text: "Read your calendar" } }), "srava's own permission")
    return seen
  })
}

test.runIf(server.browser === "chromium")("the consent card draws as its committed look, on both desktops", async () => {
  const all = { light: await looksIn("light"), dark: await looksIn("dark") }
  await expect(`${JSON.stringify(all, null, 2)}\n`).toMatchFileSnapshot("./__looks__/consent.chromium.json")
})
