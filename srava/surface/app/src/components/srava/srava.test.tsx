// The srava components keep what their looks depend on: the mode each
// draws in, and a reply set differently on the card and in the pane.
import type { ReactNode } from "react"
import { createRoot } from "react-dom/client"
import { expect, test } from "vitest"
import type { Block } from "@/bindings"
import "@/design/theme.css"
import { frame } from "@/test/host"
import { Asked } from "./asked"
import { Blocks } from "./blocks"
import { BareCard, Command, Explanation, Permission } from "./consent-card"
import { Hud, LiveLine, Waveform } from "./hud"
import { Pane } from "./pane"
import { Panel } from "./panel"
import { Note, SavedNote, SectionTitle, SettingsSheet, SheetTitle } from "./settings-sheet"
import { StepsChip } from "./steps"

/** Draws `node` alone on the page, in a root of its own. */
const draw = async (node: ReactNode) => {
  const host = document.createElement("div")
  document.body.replaceChildren(host)
  createRoot(host).render(node)
  await frame()
  await frame()
}

test("a pane is drawn in its light mode, on a ground of its own inside the panel", async () => {
  await draw(
    <Panel data-panel data-ds-mode="dark">
      <Pane data-pane />
    </Panel>,
  )
  const panel = document.querySelector("[data-panel]") as HTMLElement
  const pane = document.querySelector("[data-pane]") as HTMLElement
  expect(pane.dataset.dsMode).toBe("light")
  expect(getComputedStyle(pane).backgroundColor).not.toBe(getComputedStyle(panel).backgroundColor)
})

test("on the card a reply opens out and indents its lists further; in the pane it sits closer", async () => {
  const blocks: Block[] = [
    { block: "para", spans: [{ span: "text", text: "the answer" }] },
    { block: "list", ordered: false, items: [[{ span: "text", text: "one" }]] },
  ]
  await draw(
    <Pane>
      <div data-card>
        <Blocks blocks={blocks} />
      </div>
      <div data-pane-reply>
        <Blocks blocks={blocks} on="pane" />
      </div>
    </Pane>,
  )
  const first = (where: string) => getComputedStyle(document.querySelector(`${where} [data-block=para]`) as Element)
  const list = (where: string) => getComputedStyle(document.querySelector(`${where} ul`) as Element)
  // `leading-7` and `ml-6` on the card, `leading-5` and `ml-4` in the pane:
  // steps of the design system's 4px.
  expect(first("[data-card]").lineHeight).toBe("28px")
  expect(first("[data-pane-reply]").lineHeight).toBe("20px")
  expect(list("[data-card]").marginLeft).toBe("24px")
  expect(list("[data-pane-reply]").marginLeft).toBe("16px")
})

test("nothing asked draws nothing, and a finished turn's chip names its last step", async () => {
  await draw(
    <Pane>
      <div data-none>
        <Asked words="" mark={null} />
      </div>
      <StepsChip data-chip label="2 steps" last="Read the screenshot" />
    </Pane>,
  )
  expect(document.querySelector("[data-none]")?.childElementCount).toBe(0)
  expect(document.querySelector("[data-chip] [data-steps-label]")?.textContent).toBe("2 steps")
  expect(document.querySelector("[data-chip]")?.textContent).toContain("· Read the screenshot")
})

test("the waveform draws one bar per height, a missing one at nothing, and stops moving when still", async () => {
  await draw(
    <Hud>
      <Waveform data-moving bars={[5, null, 18]} still={false} />
      <Waveform data-still bars={[3, 3, 3]} still />
    </Hud>,
  )
  const bars = [...document.querySelectorAll<HTMLElement>("[data-moving] > i")]
  expect(bars.map((b) => b.style.height)).toEqual(["5px", "0px", "18px"])
  expect(getComputedStyle(bars[0] as Element).transitionDuration).toBe("0.08s")
  expect(getComputedStyle(document.querySelector("[data-still] > i") as Element).transitionProperty).toBe("none")
})

test("a live line runs from its end, so a long one loses its head silently", async () => {
  await draw(
    <Hud style={{ width: "120px" }}>
      <LiveLine data-line>the beginning of a long sentence that ends with what is still said</LiveLine>
    </Hud>,
  )
  const line = document.querySelector("[data-line]") as HTMLElement
  expect(getComputedStyle(line).direction).toBe("rtl")
  expect(getComputedStyle(line).textOverflow).toBe("clip")
  expect(getComputedStyle(line.firstElementChild as Element).direction).toBe("ltr")
})

test("a consent card draws no edge of its own, and a long command scrolls from its first line", async () => {
  await draw(
    <BareCard data-consent>
      <Command data-cmd>{"npm publish\n".repeat(20)}</Command>
      <Permission data-perm>Read your calendar</Permission>
      <Explanation data-why>why</Explanation>
    </BareCard>,
  )
  const card = getComputedStyle(document.querySelector("[data-consent]") as Element)
  expect(card.borderTopLeftRadius).toBe("0px")
  expect(card.backgroundColor).toBe("rgba(0, 0, 0, 0)")
  expect((card.boxShadow.match(/-?[\d.]+px/g) ?? []).every((l) => Number.parseFloat(l) === 0)).toBe(true)
  const cmd = document.querySelector("[data-cmd]") as HTMLElement
  expect(getComputedStyle(cmd).maxHeight).toBe("96px")
  expect(getComputedStyle(cmd).overflowY).toBe("auto")
  expect(cmd.scrollTop).toBe(0)
  expect(getComputedStyle(cmd).fontFamily).toContain("monospace")
  expect(getComputedStyle(document.querySelector("[data-perm]") as Element).fontWeight).toBe("600")
  expect(getComputedStyle(document.querySelector("[data-why]") as Element).webkitLineClamp).not.toBe("none")
})

test("a settings note is small, quiet by default, and says an alert in the destructive colour", async () => {
  await draw(
    <SettingsSheet data-sheet>
      <SheetTitle data-h1>Settings</SheetTitle>
      <SectionTitle data-h2>Chords</SectionTitle>
      <Note data-quiet>quiet</Note>
      <Note data-alert tone="alert">
        alert
      </Note>
      <Note data-plain tone="plain" as="div">
        plain
      </Note>
      <SavedNote data-saved />
    </SettingsSheet>,
  )
  const style = (s: string) => getComputedStyle(document.querySelector(s) as Element)
  const sheet = style("[data-sheet]")
  expect([style("[data-quiet]").fontSize, style("[data-alert]").fontSize, style("[data-plain]").fontSize]).toEqual([
    "14px",
    "14px",
    "14px",
  ])
  expect(style("[data-quiet]").color).not.toBe(sheet.color)
  expect(style("[data-alert]").color).not.toBe(style("[data-quiet]").color)
  expect(style("[data-plain]").color).toBe(sheet.color)
  expect(document.querySelector("[data-plain]")?.tagName).toBe("DIV")
  expect(style("[data-h1]").fontWeight).toBe("600")
  expect(document.querySelector("[data-saved]")?.textContent).toBe(" Saved")
  expect(document.querySelector("[data-saved] svg")?.getAttribute("aria-hidden")).toBe("true")
})
