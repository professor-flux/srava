import type { Meta, StoryObj } from "@storybook/react-vite"
import { Pane, PaneBody } from "./pane"
import { StepsChip, StepsRunning } from "./steps"

const meta: Meta<typeof StepsChip> = {
  component: StepsChip,
  args: { label: "1 step", last: "Edited overlay.css" },
  decorators: [(Story) => <Pane className="w-conversation"><PaneBody><Story /></PaneBody></Pane>],
}
export default meta
type Story = StoryObj<typeof StepsChip>

export const Over: Story = {}
export const NoCalls: Story = { args: { label: "Thought", last: null } }
export const Running: Story = { render: () => <StepsRunning label="Reading overlay.css" /> }
