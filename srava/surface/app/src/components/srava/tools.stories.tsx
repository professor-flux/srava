import type { Meta, StoryObj } from "@storybook/react-vite"
import { Pane, PaneBody } from "./pane"
import { Tools } from "./tools"

const meta: Meta<typeof Tools> = {
  component: Tools,
  args: {
    lines: [
      { id: "a", title: "Read overlay.css", badge: "read", status: "completed" },
      { id: "b", title: "Edit overlay.css", badge: "edit", status: "in_progress" },
      { id: "c", title: "Run the tests", badge: "run", status: "failed" },
    ],
  },
  decorators: [(Story) => <Pane className="w-conversation"><PaneBody><Story /></PaneBody></Pane>],
}
export default meta
type Story = StoryObj<typeof Tools>

export const Lines: Story = {}
