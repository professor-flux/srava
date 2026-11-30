import type { Meta, StoryObj } from "@storybook/react-vite"
import type { AnswerScreen } from "@/bindings"
import { Answer } from "./Answer"

const meta: Meta<typeof Answer> = { component: Answer, args: { say: () => {}, field: null } }
export default meta
type Story = StoryObj<typeof Answer>

const t = (text: string) => ({ span: "text" as const, text })
let n = 0
const next = () => ++n

export const Finished: Story = {
  args: {
    screen: {
      heading: "why does the panel flicker when it opens?",
      reply: 1,
      face: {
        kind: "finished",
        blocks: [
          { block: "para", spans: [t("The window is shown "), { span: "strong", text: "before" }, t(" the page has drawn its first frame.")] },
          { block: "heading", spans: [t("Fix")] },
          { block: "list", ordered: true, items: [[t("Measure before showing")], [t("Show on the "), { span: "emph", text: "first" }, t(" measurement")]] },
          { block: "code", text: "surface.show_after(measured)", copy: "surface.show_after(measured)" },
          { block: "note", spans: [t("Only macOS was affected.")] },
        ],
      },
      working: null,
      drawn: next(),
    } as AnswerScreen,
  },
}
export const Streaming: Story = {
  args: {
    screen: {
      heading: "what is on this screen",
      reply: 2,
      face: { kind: "streaming", id: "m1", text: "A terminal running **cargo test**, and", blocks: [{ block: "para", spans: [t("A terminal running "), { span: "strong", text: "cargo test" }, t(", and")] }] },
      working: null,
      drawn: next(),
    } as AnswerScreen,
  },
}
export const Working: Story = {
  args: {
    screen: { heading: "why does the panel flicker when it opens?", reply: 4, face: { kind: "nothing" }, working: "Reading", drawn: next() } as AnswerScreen,
  },
}
export const Field: Story = { args: { screen: null, field: { text: "" } } }
export const Long: Story = {
  args: {
    screen: {
      heading: "a question",
      reply: 3,
      face: { kind: "message", text: "line of the answer\n".repeat(80) },
      working: null,
      drawn: next(),
    } as AnswerScreen,
  },
}
export const Scannable: Story = {
  args: {
    screen: {
      heading: "what was the result of India versus Japan today",
      reply: 4,
      face: {
        kind: "finished",
        blocks: [
          { block: "para", spans: [t("India beat Japan by "), { span: "strong", text: "2 runs" }, t(" in a rain-shortened, five-over T20I at Sano.")] },
          {
            block: "table",
            header: [[], [t("Score")]],
            rows: [
              [[t("India")], [t("32/4 (5 ov)")]],
              [[t("Japan")], [t("30/3 (5 ov)")]],
            ],
            copy: "\tScore\nIndia\t32/4 (5 ov)\nJapan\t30/3 (5 ov)",
          },
          { block: "list", ordered: false, items: [[{ span: "strong", text: "Player of the Match:" }, t(" Shreyas Iyer, 16 off 12")], [t("Decided in the "), { span: "code", text: "final over" }]] },
          { block: "heading", spans: [t("Sources")] },
          { block: "list", ordered: false, items: [[{ span: "link", text: "ESPNcricinfo", url: "https://www.cricinfo.com/series/india-in-japan-2026-1552857" }]] },
        ],
      },
      working: null,
      drawn: next(),
    } as AnswerScreen,
  },
}
