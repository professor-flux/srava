import type { Meta, StoryObj } from "@storybook/react-vite"
import { ArrowUp, X } from "lucide-react"
import { IconButton } from "./icon-button"

const meta: Meta<typeof IconButton> = {
  component: IconButton,
  args: { glyph: X, "aria-label": "Close conversation" },
  decorators: [(Story) => <div data-ds-mode="light"><Story /></div>],
}
export default meta
type Story = StoryObj<typeof IconButton>

export const Close: Story = {}
export const Send: Story = { args: { glyph: ArrowUp, shape: "round", "aria-label": "Send" } }
export const SendWaiting: Story = { args: { glyph: ArrowUp, shape: "round", "aria-label": "Send", disabled: true } }
