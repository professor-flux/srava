import type { Meta, StoryObj } from "@storybook/react-vite"
import type { Block, Span } from "@/bindings"
import { Blocks } from "./blocks"
import { Pane, PaneBody } from "./pane"

const t = (text: string): Span => ({ span: "text", text })
const blocks: Block[] = [
  { block: "para", spans: [t("Done. The overlay now fades in and sits lower.")] },
  { block: "list", ordered: false, items: [[t("Lighter material")], [t("Smaller lip")]] },
  { block: "heading", spans: [t("What changed")] },
  { block: "para", spans: [t("The lip is "), { span: "code", text: "8px" }, t(" now.")] },
  { block: "code", text: ".overlay { opacity: 0.6; }", copy: ".overlay { opacity: 0.6; }" },
  { block: "note", spans: [t("Taken from the screenshot.")] },
  { block: "table", header: [[t("Part")], [t("Before")]], rows: [[[t("Lip")], [t("12px")]]], copy: null },
]

const meta: Meta<typeof Blocks> = {
  component: Blocks,
  args: { blocks },
  decorators: [(Story) => <Pane className="w-conversation"><PaneBody><Story /></PaneBody></Pane>],
}
export default meta
type Story = StoryObj<typeof Blocks>

export const OnTheCard: Story = {}
export const InThePane: Story = { args: { on: "pane" } }
export const Streaming: Story = { args: { on: "pane", face: "reply" } }
