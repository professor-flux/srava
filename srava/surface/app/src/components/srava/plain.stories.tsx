import type { Meta, StoryObj } from "@storybook/react-vite"
import { Pane, PaneBody } from "./pane"
import { Plain } from "./plain"

const meta: Meta<typeof Plain> = {
  component: Plain,
  args: { children: "exit status 1\n  at line 12" },
  decorators: [(Story) => <Pane className="w-conversation"><PaneBody><Story /></PaneBody></Pane>],
}
export default meta
type Story = StoryObj<typeof Plain>

export const Output: Story = {}
export const Thinking: Story = { args: { as: "p", children: "The lip is too tall for the notch; shrink it first." } }
