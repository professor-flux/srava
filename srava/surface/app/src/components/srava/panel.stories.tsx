import type { Meta, StoryObj } from "@storybook/react-vite"
import { Pane } from "./pane"
import { Panel } from "./panel"

// In the dark mode the page draws it in.
const meta: Meta<typeof Panel> = {
  component: Panel,
  args: { className: "w-answer p-2", children: <Pane className="flex-1" /> },
  decorators: [(Story) => <div data-ds-mode="dark"><Story /></div>],
}
export default meta
type Story = StoryObj<typeof Panel>

export const Drawn: Story = {}
