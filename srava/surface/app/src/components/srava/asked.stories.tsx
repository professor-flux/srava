import type { Meta, StoryObj } from "@storybook/react-vite"
import { Asked } from "./asked"
import { Pane, PaneBody } from "./pane"

const meta: Meta<typeof Asked> = {
  component: Asked,
  args: { words: "Can you make the overlay more subtle so that it looks good?", mark: null },
  decorators: [(Story) => <Pane className="w-conversation"><PaneBody><Story /></PaneBody></Pane>],
}
export default meta
type Story = StoryObj<typeof Asked>

export const Words: Story = {}
export const Short: Story = { args: { words: "And the corners?" } }
